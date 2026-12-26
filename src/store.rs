//! Extensions from the stores of Chrome and Edge: where they are, whether there is a newer version,
//! and what is in their files. Nothing here trusts a file before its signature was checked.

use std::{error::Error, fs, os::windows::process::CommandExt, path::Path, process::Command};

use url::{Url, form_urlencoded};
use windows::{
    Win32::Security::Cryptography::{
        BCRYPT_KEY_HANDLE, BCRYPT_PAD_PKCS1, BCRYPT_PKCS1_PADDING_INFO, BCRYPT_SHA256_ALG_HANDLE,
        BCRYPT_SHA256_ALGORITHM, BCryptDestroyKey, BCryptHash, BCryptVerifySignature,
        CERT_PUBLIC_KEY_INFO, CRYPT_DECODE_ALLOC_FLAG, CRYPT_IMPORT_PUBLIC_KEY_FLAGS,
        CryptDecodeObjectEx, CryptImportPublicKeyInfoEx2, X509_ASN_ENCODING, X509_PUBLIC_KEY_INFO,
    },
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        System::Threading::CREATE_NO_WINDOW,
    },
};

use crate::system;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Store {
    Chrome,
    Edge,
}

/// A version of an extension that can be downloaded.
#[derive(Debug, PartialEq)]
pub struct Version {
    pub id: String,
    pub version: String,
    url: String,
    /// Of the file, in hexadecimal digits.
    sha256: String,
}

impl Store {
    /// Where to ask for versions, which is also what the manifests of its extensions say.
    fn service(self) -> &'static str {
        match self {
            Self::Chrome => "https://clients2.google.com/service/update2/crx",
            Self::Edge => "https://edge.microsoft.com/extensionwebstorebase/v1/crx",
        }
    }

    /// The store that an extension comes from, by the `update_url` in its manifest.
    pub fn of(update_url: &str) -> Option<Self> {
        [Self::Chrome, Self::Edge]
            .into_iter()
            .find(|store| store.service() == update_url)
    }

    /// The newest version of each of these extensions, given by id and the version that is there.
    /// Those without a newer one may be missing. `engine` is the version of the page engine.
    pub fn newest(self, extensions: &[(String, String)], engine: &str) -> Result<Vec<Version>> {
        let mut query = form_urlencoded::Serializer::new(String::new());
        query.append_pair("response", "updatecheck");
        query.append_pair("prodversion", engine);
        query.append_pair("acceptformat", "crx3");
        for (id, version) in extensions {
            query.append_pair("x", &format!("id={id}&v={version}&uc"));
        }
        let answer = system::download(&format!("{}?{}", self.service(), query.finish()))?;
        Ok(versions(&String::from_utf8_lossy(&answer)))
    }
}

/// The store and id of the extension that the page at this address is about.
pub fn on_page(url: &str) -> Option<(Store, String)> {
    // Asked for all the time, so most addresses should not take long.
    let store = if url.starts_with("https://chromewebstore.google.com/detail/") {
        Store::Chrome
    } else if url.starts_with("https://microsoftedge.microsoft.com/addons/detail/") {
        Store::Edge
    } else {
        return None;
    };
    let url = Url::parse(url).ok()?;
    let id = url.path_segments()?.find(|part| is_id(part))?;
    Some((store, id.into()))
}

pub fn is_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Reads the answer to a question for versions, which is XML that programs wrote.
fn versions(xml: &str) -> Vec<Version> {
    fn value(tag: &str, name: &str) -> Option<String> {
        let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        let value = tag[start..].split('"').next()?;
        Some(value.replace("&amp;", "&"))
    }
    xml.split("<app ")
        .skip(1)
        .filter_map(|app| {
            let id = value(&format!(" {app}"), "appid")?;
            let check = app.split("<updatecheck").nth(1)?.split('>').next()?;
            Some(Version {
                id,
                version: value(check, "version")?,
                url: value(check, "codebase")?,
                sha256: value(check, "hash_sha256")?.to_lowercase(),
            })
        })
        .collect()
}

impl Version {
    pub fn download(&self) -> Result<Package> {
        let file = system::download(&self.url)?;
        // The store of Edge sends the address of the file safely, but not the file itself.
        let hash: String = sha256(&file)?.iter().map(|b| format!("{b:02x}")).collect();
        if hash != self.sha256 {
            return Err("the file is not the one that the store has".into());
        }
        let package = Package::read(file)?;
        if package.id() != Some(self.id.clone()) {
            return Err("the store sent another extension".into());
        }
        Ok(package)
    }
}

/// Whether version `a` comes after `b`. They are numbers with dots, and missing ones count as 0.
pub fn is_newer(a: &str, b: &str) -> bool {
    let numbers = |v: &str| {
        let mut all: Vec<u32> = v.split('.').map(|n| n.parse().unwrap_or(0)).collect();
        all.resize(all.len().max(4), 0);
        all
    };
    numbers(a) > numbers(b)
}

/// The files of an extension in one file.
pub struct Package {
    /// Who signed it, which says which extension it is. `None` for a plain .zip file.
    pub key: Option<Vec<u8>>,
    zip: Vec<u8>,
}

impl Package {
    /// Reads a .crx or .zip file, and checks the signature of a .crx file.
    pub fn read(mut file: Vec<u8>) -> Result<Self> {
        if file.starts_with(b"PK") {
            return Ok(Self {
                key: None,
                zip: file,
            });
        }
        let number = |at: usize| {
            let bytes = file.get(at..at + 4)?;
            Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
        };
        if !file.starts_with(b"Cr24") {
            return Err("This is no .crx or .zip file.".into());
        }
        if number(4) != Some(3) {
            return Err("It is made for older browsers.".into());
        }
        let start = 12 + number(8).ok_or("The file is not complete.")?;
        let header = file.get(12..start).ok_or("The file is not complete.")?;
        let key = signer(header, &file[start..])?;
        file.drain(..start);
        Ok(Self {
            key: Some(key),
            zip: file,
        })
    }

    pub fn id(&self) -> Option<String> {
        id(self.key.as_ref()?).ok()
    }

    /// Writes its files into this folder, which has to be empty.
    pub fn unpack(&self, folder: &Path) -> Result<()> {
        let zip = folder.with_extension("zip");
        fs::write(&zip, &self.zip)?;
        // A part of Windows, which refuses names that lead out of the folder.
        let tar = Path::new(&std::env::var_os("SystemRoot").ok_or("Windows is not found")?)
            .join(r"System32\tar.exe");
        let done = Command::new(tar)
            .arg("-xf")
            .arg(&zip)
            .arg("-C")
            .arg(folder)
            .creation_flags(CREATE_NO_WINDOW.0)
            .output();
        let _ = fs::remove_file(&zip);
        let done = done?;
        if !done.status.success() {
            let why = String::from_utf8_lossy(&done.stderr);
            return Err(format!("It can't be unpacked: {}", why.trim()).into());
        }
        Ok(())
    }
}

pub fn sha256(data: &[u8]) -> windows::core::Result<[u8; 32]> {
    let mut hash = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash).ok()? };
    Ok(hash)
}

/// The id of the extensions that are signed with this key.
fn id(key: &[u8]) -> windows::core::Result<String> {
    let letters = sha256(key)?;
    let letters = letters[..16].iter().flat_map(|b| [b >> 4, b & 15]);
    Ok(letters.map(|n| (b'a' + n) as char).collect())
}

/// The key that belongs to the id in the header of a .crx file, if it did sign the file.
// shortcut: only knows RSA, add ECDSA if an extension turns up that is signed with nothing else
fn signer(header: &[u8], zip: &[u8]) -> Result<Vec<u8>> {
    let signed = field(header, 10000).next().ok_or("It is not signed.")?;
    let wanted = field(signed, 1).next().ok_or("It is not signed.")?;
    for proof in field(header, 2) {
        let (Some(key), Some(signature)) = (field(proof, 1).next(), field(proof, 2).next()) else {
            continue;
        };
        if sha256(key)?[..16] != *wanted {
            continue;
        }
        let length = (signed.len() as u32).to_le_bytes();
        let message = [b"CRX3 SignedData\0", &length[..], signed, zip].concat();
        verify(key, &sha256(&message)?, signature)
            .map_err(|_| "Its signature is wrong, so someone may have changed the file.")?;
        return Ok(key.into());
    }
    Err("It is not signed by the one who made it.".into())
}

/// The values of a field in a message of Protocol Buffers. Stops at what it does not know.
fn field(message: &[u8], wanted: u64) -> impl Iterator<Item = &[u8]> {
    let mut rest = message;
    std::iter::from_fn(move || {
        loop {
            let tag = number(&mut rest)?;
            let value = match tag & 7 {
                0 => {
                    number(&mut rest)?;
                    continue;
                }
                2 => {
                    let length = usize::try_from(number(&mut rest)?).ok()?;
                    let (value, after) = rest.split_at_checked(length)?;
                    rest = after;
                    value
                }
                _ => return None,
            };
            if tag >> 3 == wanted {
                return Some(value);
            }
        }
    })
}

fn number(rest: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (byte, after) = rest.split_first()?;
        *rest = after;
        value |= ((byte & 127) as u64) << shift;
        if byte & 128 == 0 {
            return Some(value);
        }
    }
    None
}

/// Checks an RSA signature of a SHA-256 hash.
fn verify(key: &[u8], hash: &[u8], signature: &[u8]) -> windows::core::Result<()> {
    let padding = BCRYPT_PKCS1_PADDING_INFO {
        pszAlgId: BCRYPT_SHA256_ALGORITHM,
    };
    let (mut info, mut size) = (std::ptr::null_mut::<CERT_PUBLIC_KEY_INFO>(), 0);
    let mut handle = BCRYPT_KEY_HANDLE::default();
    unsafe {
        CryptDecodeObjectEx(
            X509_ASN_ENCODING,
            X509_PUBLIC_KEY_INFO,
            key,
            CRYPT_DECODE_ALLOC_FLAG,
            None,
            Some((&raw mut info).cast()),
            &mut size,
        )?;
        let imported = CryptImportPublicKeyInfoEx2(
            X509_ASN_ENCODING,
            info,
            CRYPT_IMPORT_PUBLIC_KEY_FLAGS::default(),
            None,
            &mut handle,
        );
        LocalFree(Some(HLOCAL(info.cast())));
        imported?;
        let right = BCryptVerifySignature(
            handle,
            Some((&raw const padding).cast()),
            hash,
            signature,
            BCRYPT_PAD_PKCS1,
        );
        let _ = BCryptDestroyKey(handle);
        right.ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_extension_of_a_page() {
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        for (url, store) in [
            (
                "https://chromewebstore.google.com/detail/dark-reader/",
                Store::Chrome,
            ),
            ("https://chromewebstore.google.com/detail/", Store::Chrome),
            (
                "https://microsoftedge.microsoft.com/addons/detail/dark-reader/",
                Store::Edge,
            ),
        ] {
            let found = on_page(&format!("{url}{id}?hl=en"));
            assert_eq!(found, Some((store, id.into())));
        }
        let other = format!("https://chromewebstore.google.com.evil.example/detail/x/{id}");
        assert_eq!(on_page(&other), None);
        assert_eq!(
            on_page("https://chromewebstore.google.com/detail/themes"),
            None
        );
        assert_eq!(
            Store::of("https://clients2.google.com/service/update2/crx"),
            Some(Store::Chrome)
        );
        assert_eq!(Store::of("https://example.com/updates.xml"), None);
    }

    #[test]
    fn reads_versions() {
        let xml = r#"<?xml version="1.0"?><gupdate><daystart elapsed_days="1"/>
            <app appid="a" status="ok"><updatecheck status="ok" codebase="http://x.example/f?a=1&amp;b=2" version="1.2" hash_sha256="AB" /></app>
            <app appid="b" status="ok"><updatecheck status="noupdate"/></app>
            <app appid="c" status="error-unknownApplication"/></gupdate>"#;
        let found = Version {
            id: "a".into(),
            version: "1.2".into(),
            url: "http://x.example/f?a=1&b=2".into(),
            sha256: "ab".into(),
        };
        assert_eq!(versions(xml), [found]);
        assert!(is_newer("1.10", "1.9.9") && is_newer("2", "1.0.0.9"));
        assert!(!is_newer("4.9.138.0", "4.9.138") && !is_newer("1.2", "1.10"));
    }

    #[test]
    fn refuses_files_that_are_not_signed() {
        let why = |file: &[u8]| match Package::read(file.into()) {
            Ok(_) => String::new(),
            Err(error) => error.to_string(),
        };
        assert_eq!(why(b"PK\x03\x04"), "");
        assert_eq!(why(b"<html>"), "This is no .crx or .zip file.");
        assert_eq!(
            why(b"Cr24\x03\0\0\0\xff\xff\xff\x7f"),
            "The file is not complete."
        );
        assert_eq!(why(b"Cr24\x03\0\0\0"), "The file is not complete.");
        assert_eq!(why(b"Cr24\x03\0\0\0\0\0\0\0PK"), "It is not signed.");
        assert_eq!(
            field(&[0x12, 0xff, 0xff, 0xff, 0xff, 0x0f, 1], 2).next(),
            None
        );
    }

    /// With real files: `CRX=<file> cargo test -- --ignored signature`.
    #[test]
    #[ignore = "needs a .crx file"]
    fn signature() {
        let file = fs::read(std::env::var_os("CRX").unwrap()).unwrap();
        println!("{:?}", Package::read(file.clone()).unwrap().id());
        for at in [file.len() - 1, file.len() / 2] {
            let mut changed = file.clone();
            changed[at] ^= 1;
            assert!(Package::read(changed).is_err_and(|e| e.to_string().contains("signature")));
        }
    }
}
