//! Secrets off Windows. Saving a password needs the Android Keystore, which comes later: until then nothing is
//! stored, so no password ever lands in the data file in the clear.

use serde_json::Value;

const NOT_YET: &str = "Sandi belum bisa disimpan di Android.";
const SEALED: &str = "rj-tools-sealed";

pub fn protect(_plain: &str) -> Result<String, String> {
    Err(NOT_YET.into())
}

pub fn unprotect(_text: &str) -> Result<String, String> {
    Err(NOT_YET.into())
}

pub fn seal(_passphrase: &str, _plain: &[u8]) -> Result<Value, String> {
    Err(NOT_YET.into())
}

/// Same test as on Windows: only the file's own marker.
pub fn is_sealed(file: &Value) -> bool {
    file["format"] == SEALED
}

pub fn open(_passphrase: &str, _file: &Value) -> Result<Vec<u8>, String> {
    Err(NOT_YET.into())
}
