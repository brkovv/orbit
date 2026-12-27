//! Номер учётной записи PSN. Вход проходит на сайте Sony в браузере; сюда попадает только адрес страницы после входа.
use crate::crypt;
use windows::core::*;
use windows::Win32::Networking::WinHttp::*;

// открытые данные официального клиента для Windows, как в chiaki-ng/scripts/psn-account-id.py
const ID: &str = "ba495a24-818c-472b-b12d-ff231c1b5745";
const PASS: &str = "mvaiZkRsAsI1IBkY";
const HOST: &str = "auth.api.sonyentertainmentnetwork.com";
const BACK: &str = "https://remoteplay.dl.playstation.net/remoteplay/redirect";

pub fn page() -> String { format!("https://{HOST}/2.0/oauth/authorize?service_entity=urn:service-entity:psn&response_type=code&client_id={ID}&redirect_uri={BACK}&scope=psn:clientapp&request_locale=ru_RU&ui=pr&service_logo=ps&layout_type=popup&smcid=remoteplay&prompt=always&PlatformPrivacyWs1=minimal&") }
/// Код из адреса, на который браузер перешёл после входа.
pub fn code(url: &str) -> Option<String> {
    let u = url.trim();
    if !u.starts_with(BACK) { return None }
    let c: String = u.split(['?', '&', '#']).find_map(|p| p.strip_prefix("code="))?.to_string();
    if c.is_empty() || !c.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.%~".contains(&b)) { None } else { Some(c) }
}
struct H(*mut core::ffi::c_void);
impl Drop for H { fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = WinHttpCloseHandle(self.0); } } } }
fn ask(verb: &str, path: &str, body: &str) -> std::result::Result<serde_json::Value, String> { unsafe {
    let bad = |_| "Не удалось связаться с сервером Sony. Проверьте интернет".to_string();
    let s = H(WinHttpOpen(w!("OrbitPlay/1.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0));
    let c = H(WinHttpConnect(s.0, &HSTRING::from(HOST), 443, 0));
    let r = H(WinHttpOpenRequest(c.0, &HSTRING::from(verb), &HSTRING::from(path), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE));
    if r.0.is_null() { return Err(bad(())) }
    let head: Vec<u16> = format!("Authorization: Basic {}\r\nContent-Type: application/x-www-form-urlencoded\r\n", crypt::b64(format!("{ID}:{PASS}").as_bytes())).encode_utf16().collect();
    WinHttpSendRequest(r.0, Some(&head), if body.is_empty() { None } else { Some(body.as_ptr() as _) }, body.len() as u32, body.len() as u32, 0).map_err(|_| bad(()))?;
    WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(|_| bad(()))?;
    let mut d = vec![];
    let mut b = [0u8; 4096];
    loop {
        let mut n = 0;
        WinHttpReadData(r.0, b.as_mut_ptr() as _, 4096, &mut n).map_err(|_| bad(()))?;
        if n == 0 || d.len() > 1 << 20 { break }
        d.extend_from_slice(&b[..n as usize]);
    }
    serde_json::from_slice(&d).map_err(|_| "Сервер Sony ответил непонятно. Попробуйте ещё раз".into())
} }
/// Номер учётной записи (base64) по адресу страницы после входа.
pub fn account(url: &str) -> std::result::Result<String, String> {
    let c = code(url).ok_or("Это не тот адрес. Нужен адрес страницы, которая открылась после входа")?;
    let old = "Ссылка уже не действует: войдите ещё раз и вставьте новый адрес";
    let t = ask("POST", "/2.0/oauth/token", &format!("grant_type=authorization_code&code={c}&redirect_uri={BACK}&"))?;
    let t = t["access_token"].as_str().filter(|t| t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).ok_or(old)?.to_string();
    let i = ask("GET", &format!("/2.0/oauth/token/{t}"), "")?;
    let id = i["user_id"].as_str().and_then(|v| v.parse::<u64>().ok()).or(i["user_id"].as_u64()).ok_or(old)?;
    Ok(crypt::b64(&id.to_le_bytes()))
}
#[test]
fn address_after_login() {
    assert_eq!(code(" https://remoteplay.dl.playstation.net/remoteplay/redirect?code=v3.Ab-1&cid=5 ").as_deref(), Some("v3.Ab-1"));
    assert_eq!(code("https://example.com/?code=1"), None);
    assert_eq!(code("https://remoteplay.dl.playstation.net/remoteplay/redirect?error=x"), None);
}
