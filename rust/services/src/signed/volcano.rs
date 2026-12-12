//! Request signing for the TranslateText API. The client sends the exact byte
//! slice passed to this function. Re-serializing a map can change its order.
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

pub(super) const QUERY: &str = "Action=TranslateText&Version=2020-06-01";

fn hmac_sha256(key: &[u8], value: &str) -> Result<Vec<u8>, &'static str> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| "Invalid access key.")?;
    mac.update(value.as_bytes());
    Ok(mac.finalize().into_bytes().to_vec())
}

pub(super) fn signing_headers(
    key: &str,
    account: &str,
    date: &str,
    host: &str,
    body: &[u8],
) -> Result<[(&'static str, String); 4], &'static str> {
    let host = host.replace("https://", "");
    let headers = "content-type;host;x-date";
    let payload_hash = hex::encode(Sha256::digest(body));
    let canon = format!(
        "POST\n/\n{QUERY}\ncontent-type:application/json\nhost:{}\nx-date:{date}\n\n{headers}\n{payload_hash}",
        host.trim()
    );
    let short = date.get(..8).ok_or("Invalid signing date.")?;
    let scope = format!("{short}/cn-north-1/translate/request");
    let signed = format!(
        "HMAC-SHA256\n{date}\n{scope}\n{}",
        hex::encode(Sha256::digest(canon.as_bytes()))
    );
    let mut signing_key = key.as_bytes().to_owned();
    for component in [short, "cn-north-1", "translate", "request"] {
        signing_key = hmac_sha256(&signing_key, component)?;
    }
    let signature = hex::encode(hmac_sha256(&signing_key, &signed)?);
    // Match the original two spaces before SignedHeaders.
    let authorization = format!(
        "HMAC-SHA256 Credential={account}/{scope},  SignedHeaders={headers}, Signature={signature}"
    );
    Ok([
        ("Authorization", authorization),
        ("Content-Type", "application/json".to_owned()),
        ("Host", host),
        ("X-Date", date.to_owned()),
    ])
}
