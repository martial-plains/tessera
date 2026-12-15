use crate::library::Res;
use hmac::{Hmac, Mac};
use sha1::Sha1;
use std::time::{SystemTime, UNIX_EPOCH};

const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

pub fn secret() -> Res<String> {
    let mut bytes = [0u8; 20];
    getrandom::getrandom(&mut bytes).map_err(|e| e.to_string())?;
    Ok(encode(&bytes))
}

fn encode(bytes: &[u8]) -> String {
    let mut output = String::new();
    let (mut buffer, mut bits) = (0u32, 0u32);
    for byte in bytes {
        buffer = (buffer << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            output.push(BASE32[((buffer >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 { output.push(BASE32[((buffer << (5 - bits)) & 31) as usize] as char); }
    output
}

fn decode(secret: &str) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    let (mut buffer, mut bits) = (0u32, 0u32);
    for byte in secret.bytes().filter(|b| *b != b'=') {
        let value = BASE32.iter().position(|v| *v == byte.to_ascii_uppercase())? as u32;
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            output.push((buffer >> bits) as u8);
        }
    }
    Some(output)
}

fn hotp(secret: &[u8], counter: u64, digits: u32) -> Option<String> {
    let mut mac = Hmac::<Sha1>::new_from_slice(secret).ok()?;
    mac.update(&counter.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = usize::from(digest[19] & 0x0f);
    let binary = (u32::from(digest[offset] & 0x7f) << 24)
        | (u32::from(digest[offset + 1]) << 16)
        | (u32::from(digest[offset + 2]) << 8)
        | u32::from(digest[offset + 3]);
    let modulus = 10u32.checked_pow(digits)?;
    Some(format!("{:0width$}", binary % modulus, width = digits as usize))
}

pub fn verify(secret: &str, code: &str, now: u64) -> bool {
    let code = code.trim();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) { return false }
    let Some(key) = decode(secret) else { return false };
    let counter = now / 30;
    [counter.saturating_sub(1), counter, counter.saturating_add(1)].into_iter().any(|tick| {
        let Some(expected) = hotp(&key, tick, 6) else { return false };
        expected.bytes().zip(code.bytes()).fold(0u8, |diff, (a, b)| diff | (a ^ b)) == 0
    })
}

pub fn current(secret: &str, code: &str) -> bool {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    verify(secret, code, now)
}

#[cfg(test)]
pub fn code(secret: &str) -> Res<String> {
    let key=decode(secret).ok_or("Invalid authenticator secret")?;
    let now=SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    hotp(&key,now/30,6).ok_or_else(||"Could not generate an authenticator code".into())
}

fn escaped(value: &str) -> String {
    value.bytes().map(|b| {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() }
        else { format!("%{b:02X}") }
    }).collect()
}

pub fn uri(username: &str, secret: &str) -> String {
    format!("otpauth://totp/Tessera%3A{}?secret={secret}&issuer=Tessera&algorithm=SHA1&digits=6&period=30",
        escaped(username))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_rfc_4226_truncation_and_accepts_only_valid_totp_codes() {
        let key = b"12345678901234567890";
        assert_eq!(hotp(key, 1, 8).as_deref(), Some("94287082"));
        let secret = encode(key);
        let code = hotp(key, 59 / 30, 6).unwrap();
        assert!(verify(&secret, &code, 59));
        assert!(!verify(&secret, "12345x", 59));
        assert!(!verify(&secret, "123456", 59 + 120));
    }
}
