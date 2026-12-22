use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::{rngs::OsRng, RngCore};
use reqwest::blocking::Client;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const CLIENT_ID: &str = "1584170240390996091";
pub const GUILD_ID: &str = "1263889387779784876";
pub const REQUIRED_ROLE_ID: &str = "1583889259834777651";
pub const REDIRECT_URI: &str = "http://127.0.0.1:4174/oauth/callback";
const PROFILE_REFRESH_SECONDS: i64 = 24 * 60 * 60;

#[derive(Default)]
pub struct Session {
    pub pending_state: Option<String>,
    pub verifier: Option<String>,
    pub authorized: bool,
    pub identity_verified: bool,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub message: Option<String>,
    refresh_token: Option<String>,
    discord_id: Option<String>,
    last_verified: i64,
}

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64 }
fn random_url_token() -> String { let mut bytes = [0u8; 32]; OsRng.fill_bytes(&mut bytes); URL_SAFE_NO_PAD.encode(bytes) }
fn client() -> Result<Client, String> { Client::builder().user_agent("HavenMinecraftControl/0.3.25").timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string()) }

pub fn begin(session: &mut Session) -> Result<String, String> {
    session.authorized = false; session.identity_verified = false; session.message = Some("Ожидается подтверждение Discord…".into());
    let state = random_url_token(); let verifier = random_url_token();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    session.pending_state = Some(state.clone()); session.verifier = Some(verifier);
    Ok(format!("https://discord.com/oauth2/authorize?client_id={CLIENT_ID}&redirect_uri={}&response_type=code&scope=identify%20guilds.members.read&state={state}&code_challenge={challenge}&code_challenge_method=S256", super::enc(REDIRECT_URI)))
}

pub fn status(session: &Session) -> Value { json!({"authorized":session.authorized,"identity_verified":session.identity_verified,"name":session.display_name,"avatar":session.avatar_url,"message":session.message}) }

fn profile_and_role(session: &mut Session, access: &str) -> Result<(), String> {
    let client = client()?;
    let me_response = client.get("https://discord.com/api/v10/users/@me").bearer_auth(access).send().map_err(|e| format!("Discord profile lookup failed: {e}"))?;
    if !me_response.status().is_success() { return Err(format!("Discord profile lookup returned {}", me_response.status())); }
    let me: Value = me_response.json().map_err(|e| e.to_string())?;
    let id = me["id"].as_str().ok_or("Discord did not return a user ID")?.to_string();
    let name = me["global_name"].as_str().filter(|s| !s.is_empty()).or_else(|| me["username"].as_str()).unwrap_or("Discord user").to_string();
    let avatar = me["avatar"].as_str().filter(|a| !a.is_empty()).map(|hash| format!("https://cdn.discordapp.com/avatars/{id}/{hash}.png?size=128")).or_else(|| id.parse::<u64>().ok().map(|snowflake| format!("https://cdn.discordapp.com/embed/avatars/{}.png", (snowflake >> 22) % 6)));
    let member_response = client.get(format!("https://discord.com/api/v10/users/@me/guilds/{GUILD_ID}/member")).bearer_auth(access).send().map_err(|e| format!("Guild role check failed: {e}"))?;
    if !member_response.status().is_success() { return Err("Аккаунт Discord не состоит на нужном сервере или разрешение guilds.members.read не выдано.".into()); }
    let member: Value = member_response.json().map_err(|e| e.to_string())?;
    let has_role = member["roles"].as_array().map(|roles| roles.iter().any(|r| r.as_str() == Some(REQUIRED_ROLE_ID))).unwrap_or(false);
    if !has_role { return Err("На аккаунте нет роли, необходимой для доступа к Haven.".into()); }
    session.discord_id = Some(id); session.display_name = Some(name); session.avatar_url = avatar;
    session.identity_verified = true; session.authorized = false; session.last_verified = now();
    session.message = Some("Discord и требуемая роль подтверждены. Нужен второй фактор пароля и индивидуальная выдача доступа.".into());
    Ok(())
}

fn save_refresh_token(token: &str) -> Result<(), String> {
    let bytes = serde_json::to_vec(&json!({"refresh_token":token})).map_err(|e| e.to_string())?;
    super::secure_store::save(&bytes)
}

pub fn finish(session: &mut Session, code: &str, returned_state: &str, issuer: &str, error: &str) -> Result<String, String> {
    let expected = session.pending_state.as_deref().ok_or("Нет активного запроса входа. Нажми «Войти через Discord» ещё раз.")?;
    if expected != returned_state { return Err("Проверка OAuth state не прошла. Повтори вход.".into()); }
    // Discord may omit `iss`; when supplied, accept only Discord's canonical issuer.
    if !issuer.is_empty() && issuer != "https://discord.com" { return Err("OAuth issuer не совпал с Discord. Повтори вход.".into()); }
    session.pending_state = None;
    if !error.is_empty() { session.verifier = None; return Err(format!("Discord отказал в авторизации: {error}")); }
    let verifier = session.verifier.take().ok_or("PKCE verifier потерян. Повтори вход.")?;
    if code.is_empty() { return Err("Discord не вернул authorization code.".into()); }
    let client = client()?;
    let response = client.post("https://discord.com/api/oauth2/token").form(&[("client_id", CLIENT_ID), ("grant_type", "authorization_code"), ("code", code), ("redirect_uri", REDIRECT_URI), ("code_verifier", verifier.as_str())]).send().map_err(|e| format!("Token exchange failed: {e}"))?;
    let status = response.status(); let body: Value = response.json().map_err(|e| format!("Invalid token response: {e}"))?;
    if !status.is_success() { return Err(format!("Discord token exchange returned {status}: {}", body["error_description"].as_str().or(body["error"].as_str()).unwrap_or("unknown error"))); }
    let access = body["access_token"].as_str().ok_or("Discord response did not contain an access token")?;
    let refresh = body["refresh_token"].as_str().map(str::to_string);
    profile_and_role(session, access)?;
    if let Some(refresh) = refresh {
        if let Err(error) = save_refresh_token(&refresh) {
            session.authorized = false;
            session.message = Some(format!("Не удалось безопасно сохранить Discord-сессию: {error}"));
            return Err(error);
        }
        session.refresh_token = Some(refresh);
    } else {
        // Discord does not support the OAuth `offline_access` scope. Login still works when
        // the token response omits refresh_token; the user may need to sign in again next launch.
        session.refresh_token = None;
        session.message = Some("Discord и требуемая роль подтверждены. Повторный вход может понадобиться после перезапуска Haven.".into());
    }
    Ok(session.display_name.clone().unwrap_or_else(|| "Discord user".into()))
}

/// Runs at launch and on scheduled checks. The rotating refresh token is stored only under DPAPI.
pub fn restore_or_refresh(session: &mut Session) -> Result<(), String> {
    session.authorized = false;
    session.identity_verified = false;
    if session.refresh_token.is_none() {
        let bytes = super::secure_store::load()?;
        let data: Value = serde_json::from_slice(&bytes).map_err(|e| format!("Saved Discord session is invalid: {e}"))?;
        session.refresh_token = data["refresh_token"].as_str().map(str::to_string);
    }
    let old = session.refresh_token.clone().ok_or("No saved Discord session")?;
    let response = client()?.post("https://discord.com/api/oauth2/token").form(&[("client_id", CLIENT_ID), ("grant_type", "refresh_token"), ("refresh_token", old.as_str())]).send().map_err(|e| format!("Discord session refresh failed: {e}"))?;
    let status = response.status(); let body: Value = response.json().map_err(|e| e.to_string())?;
    if !status.is_success() { session.authorized = false; session.message = Some("Discord-сессия истекла. Войди через Discord ещё раз.".into()); let _ = super::secure_store::clear(); session.refresh_token = None; return Err(format!("Refresh rejected: {status}")); }
    let access = body["access_token"].as_str().ok_or("Refresh response did not contain an access token")?;
    let next = body["refresh_token"].as_str().unwrap_or(&old).to_string();
    profile_and_role(session, access)?;
    save_refresh_token(&next)?; session.refresh_token = Some(next);
    Ok(())
}

pub fn should_refresh(session: &Session) -> bool { session.last_verified == 0 || now() - session.last_verified >= PROFILE_REFRESH_SECONDS }
pub fn logout(session: &mut Session) -> Result<(), String> { session.authorized = false; session.identity_verified = false; session.refresh_token = None; session.display_name = None; session.avatar_url = None; session.discord_id = None; session.last_verified = 0; super::secure_store::clear() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorization_request_uses_registered_redirect_uri() {
        let url = begin(&mut Session::default()).expect("authorization URL");
        assert_eq!(REDIRECT_URI, "http://127.0.0.1:4174/oauth/callback");
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A4174%2Foauth%2Fcallback"));
    }

    #[test]
    fn authorization_request_uses_discord_scopes() {
        let url = begin(&mut Session::default()).expect("authorization URL");
        assert!(url.contains("scope=identify%20guilds.members.read"));
        assert!(!url.contains("offline_access"));
    }
}
