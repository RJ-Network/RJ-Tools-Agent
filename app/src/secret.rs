//! Protecting account passwords. Two separate jobs, both with the Windows crypto already on every PC:
//! - `protect`/`unprotect`: DPAPI, tied to this Windows user. This is how a password sits in the state file.
//! - `seal`/`open`: a passphrase of the user's own (PBKDF2-SHA256, 200 000 rounds, then AES-256-GCM) for an
//!   export file that carries passwords. A wrong passphrase or a changed file is refused, never half-read.

use base64::Engine;
use serde_json::{json, Value};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::*;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const ENTROPY: &[u8] = b"RJTools-account-secret-v1";
const ROUNDS: u64 = 200_000;
const SEALED: &str = "rj-tools-sealed";

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 }
}

/// Bytes Windows allocated for us, copied out and freed.
fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { LocalFree(Some(HLOCAL(out.pbData.cast()))) };
    bytes
}

pub fn protect(plain: &str) -> Result<String, String> {
    let (input, entropy, mut out) = (blob(plain.as_bytes()), blob(ENTROPY), CRYPT_INTEGER_BLOB::default());
    unsafe { CryptProtectData(&input, PCWSTR::null(), Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.map_err(|_| "Password tidak bisa diamankan di PC ini.".to_string())?;
    Ok(B64.encode(take(out)))
}

pub fn unprotect(text: &str) -> Result<String, String> {
    let bytes = B64.decode(text).map_err(|_| "Data password rusak.".to_string())?;
    let (input, entropy, mut out) = (blob(&bytes), blob(ENTROPY), CRYPT_INTEGER_BLOB::default());
    unsafe { CryptUnprotectData(&input, None, Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }
        .map_err(|_| "Password tidak bisa dibuka (dibuat di PC atau akun Windows lain?).".to_string())?;
    String::from_utf8(take(out)).map_err(|_| "Data password rusak.".to_string())
}

fn ok(status: windows::Win32::Foundation::NTSTATUS) -> Result<(), String> {
    if status.0 >= 0 { Ok(()) } else { Err(format!("Enkripsi gagal ({:#x}).", status.0)) }
}

fn random(buffer: &mut [u8]) -> Result<(), String> {
    ok(unsafe { BCryptGenRandom(None, buffer, BCRYPTGENRANDOM_FLAGS(2)) })
}

/// A 256-bit key from the passphrase.
fn key_from(passphrase: &str, salt: &[u8], rounds: u64) -> Result<[u8; 32], String> {
    let mut alg = BCRYPT_ALG_HANDLE::default();
    ok(unsafe { BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, PCWSTR::null(), BCRYPT_ALG_HANDLE_HMAC_FLAG) })?;
    let mut key = [0u8; 32];
    let made = ok(unsafe { BCryptDeriveKeyPBKDF2(alg, Some(passphrase.as_bytes()), Some(salt), rounds, &mut key, 0) });
    let _ = unsafe { BCryptCloseAlgorithmProvider(alg, 0) };
    made.map(|_| key)
}

/// Run AES-GCM once. `encrypt`: `data` is the plain text and the tag is written to `tag`. Otherwise `data` is
/// the cipher text and `tag` must match.
fn gcm(key: &[u8; 32], nonce: &[u8; 12], tag: &mut [u8; 16], data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    let mut alg = BCRYPT_ALG_HANDLE::default();
    ok(unsafe { BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_AES_ALGORITHM, PCWSTR::null(), BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0)) })?;
    let mode: Vec<u8> = "ChainingModeGCM\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut handle = BCRYPT_KEY_HANDLE::default();
    let run = (|| {
        ok(unsafe { BCryptSetProperty(BCRYPT_HANDLE(alg.0), BCRYPT_CHAINING_MODE, &mode, 0) })?;
        ok(unsafe { BCryptGenerateSymmetricKey(alg, &mut handle, None, key, 0) })?;
        let mut nonce_copy = *nonce;
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: std::mem::size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce_copy.as_mut_ptr(),
            cbNonce: 12,
            pbTag: tag.as_mut_ptr(),
            cbTag: 16,
            ..Default::default()
        };
        let mut out = vec![0u8; data.len()];
        let mut written = 0u32;
        let info_ptr = Some(&info as *const _ as *const core::ffi::c_void);
        let status = if encrypt {
            unsafe { BCryptEncrypt(handle, Some(data), info_ptr, None, Some(&mut out), &mut written, BCRYPT_FLAGS(0)) }
        } else {
            unsafe { BCryptDecrypt(handle, Some(data), info_ptr, None, Some(&mut out), &mut written, BCRYPT_FLAGS(0)) }
        };
        ok(status)?;
        out.truncate(written as usize);
        Ok(out)
    })();
    unsafe {
        if !handle.0.is_null() {
            let _ = BCryptDestroyKey(handle);
        }
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
    }
    run
}

/// Encrypt `plain` under the passphrase. The result is plain JSON text, safe to store in a file.
pub fn seal(passphrase: &str, plain: &[u8]) -> Result<Value, String> {
    let (mut salt, mut nonce, mut tag) = ([0u8; 16], [0u8; 12], [0u8; 16]);
    random(&mut salt)?;
    random(&mut nonce)?;
    let key = key_from(passphrase, &salt, ROUNDS)?;
    let data = gcm(&key, &nonce, &mut tag, plain, true)?;
    Ok(json!({ "format": SEALED, "version": 1, "kdf": "pbkdf2-sha256", "rounds": ROUNDS, "cipher": "aes-256-gcm",
        "salt": B64.encode(salt), "nonce": B64.encode(nonce), "tag": B64.encode(tag), "data": B64.encode(data) }))
}

pub fn is_sealed(file: &Value) -> bool {
    file["format"] == SEALED
}

pub fn open(passphrase: &str, file: &Value) -> Result<Vec<u8>, String> {
    let bad = || "Berkas terenkripsi rusak atau bukan dari RJ Tools.".to_string();
    let field = |name: &str| B64.decode(file[name].as_str().ok_or_else(bad)?).map_err(|_| bad());
    let rounds = file["rounds"].as_u64().filter(|r| (10_000..=2_000_000).contains(r)).ok_or_else(bad)?;
    let (salt, nonce, tag, data) = (field("salt")?, field("nonce")?, field("tag")?, field("data")?);
    let (nonce, mut tag): ([u8; 12], [u8; 16]) = (nonce.try_into().map_err(|_| bad())?, tag.try_into().map_err(|_| bad())?);
    if file["kdf"] != "pbkdf2-sha256" || file["cipher"] != "aes-256-gcm" || salt.len() != 16 {
        return Err(bad());
    }
    let key = key_from(passphrase, &salt, rounds)?;
    gcm(&key, &nonce, &mut tag, &data, false).map_err(|_| "Passphrase salah atau berkas diubah.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trips_and_does_not_keep_the_text() {
        let sealed = protect("Sandi-Uji-77!").unwrap();
        assert!(!sealed.contains("Sandi") && B64.decode(&sealed).unwrap().windows(5).all(|w| w != b"Sandi"));
        assert_eq!(unprotect(&sealed).unwrap(), "Sandi-Uji-77!");
        assert!(unprotect("bukan-base64!!").is_err() && unprotect(&B64.encode("pendek")).is_err());
    }

    #[test]
    fn a_passphrase_file_opens_only_with_the_right_passphrase_and_unchanged() {
        let file = seal("kata kunci panjang", "rahasia ✓".as_bytes()).unwrap();
        assert!(is_sealed(&file) && !file.to_string().contains("rahasia"));
        assert_eq!(open("kata kunci panjang", &file).unwrap(), "rahasia ✓".as_bytes());
        assert!(open("salah", &file).is_err());
        let mut changed = file.clone();
        let mut data = B64.decode(changed["data"].as_str().unwrap()).unwrap();
        data[0] ^= 1;
        changed["data"] = json!(B64.encode(data));
        assert!(open("kata kunci panjang", &changed).is_err());
        let mut few = file.clone();
        few["rounds"] = json!(1);
        assert!(open("kata kunci panjang", &few).is_err(), "a file cannot ask for a trivial key derivation");
        assert_ne!(seal("x", b"a").unwrap()["salt"], seal("x", b"a").unwrap()["salt"], "fresh salt each time");
    }
}
