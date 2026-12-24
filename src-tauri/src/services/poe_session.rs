//! The POESESSID Agora reads pathofexile.com with (live search, stash).
//!
//! Candidates, in order: the Trade Site tab's login (the WebView2 profile's
//! cookie, set when the user signs in there, and kept between starts), then the
//! one saved in Windows Credential Manager (pasted in the Stash view). Either is
//! sent only to pathofexile.com; the webview's is never stored by Agora itself.
//! If the user wants searches to run as their account, the Trade Site login is
//! copied into the search view's own WebView2 profile (`replace_login`).
//!
//! Every Agora webview except the search view (`search_view`) shares
//! one WebView2 profile, so the cookie can be read through the main window's webview
//! before the Trade Site tab has been opened this session.

use tauri::{AppHandle, Manager};

use super::config_service;

const SITE: &str = "https://www.pathofexile.com/";

/// The POESESSID of the Trade Site login, if the user is signed in there
pub fn trade_site_session(app: &AppHandle) -> Option<String> {
    for label in ["trade-browser", "trade-bridge", "main"] {
        let Some(webview) = app.get_webview(label) else { continue };
        match read_session(&webview) {
            Ok(session) => return session,
            Err(e) => eprintln!("[PoeSession] cookies of '{}' unreadable: {}", label, e),
        }
    }
    None
}

fn read_session(webview: &tauri::Webview) -> Result<Option<String>, String> {
    let url: tauri::Url = SITE.parse().map_err(|e| format!("{}", e))?;
    let cookies = webview.cookies_for_url(url).map_err(|e| e.to_string())?;
    Ok(cookies
        .into_iter()
        .find(|c| c.name() == "POESESSID" && !c.value().trim().is_empty())
        .map(|c| c.value().trim().to_string()))
}

/// What a login on pathofexile.com is made of: the session, and a token for the
/// trade API. Either one alone still gets signed-in answers.
#[cfg(windows)]
const LOGIN: [&str; 2] = ["POESESSID", "POETOKEN"];

/// One login cookie, exactly as the browser profile holds it. No `Debug`: the
/// value must not end up in a log.
#[derive(Clone)]
pub struct LoginCookie {
    pub name: String,
    pub value: String,
    domain: String,
    path: String,
    expires: Option<f64>,
    secure: bool,
    http_only: bool,
    same_site: i32,
}

/// The Trade Site tab's login cookies (also a signed-out visitor's session)
pub async fn trade_site_login(app: &AppHandle) -> Vec<LoginCookie> {
    for label in ["trade-browser", "trade-bridge", "main"] {
        let Some(webview) = app.get_webview(label) else { continue };
        match login_in(&webview).await {
            Ok(login) => return login,
            Err(e) => eprintln!("[PoeSession] login of '{}' unreadable: {}", label, e),
        }
    }
    Vec::new()
}

/// Names only, for the log
pub fn names(login: &[LoginCookie]) -> String {
    login.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// Does `have` already hold the same login as `want`?
pub fn same_login(have: &[LoginCookie], want: &[LoginCookie]) -> bool {
    let get = |l: &[LoginCookie], name: &str| l.iter().find(|c| c.name == name).map(|c| c.value.clone());
    // Each profile gets its own, newer token from the site: that one is there is enough
    get(have, "POESESSID") == get(want, "POESESSID")
        && (get(have, "POETOKEN").is_some() || get(want, "POETOKEN").is_none())
}

/// Replace a webview's login with this one (empty: sign it out), leaving other
/// cookies (Cloudflare's pass) alone, and make sure the old one is gone.
/// Not Tauri's `set_cookie`: it drops the leading dot of the domain, and
/// WebView2 then doesn't send the cookie to www.pathofexile.com.
pub async fn replace_login(webview: &tauri::Webview, login: Vec<LoginCookie>) -> Result<(), String> {
    let before = login_in(webview).await?;
    let wanted = login.clone();
    native::with_core(webview, move |core, tx| native::replace(core, wanted, tx)).await?;
    let after = login_in(webview).await?;
    let holds = |l: &[LoginCookie], c: &LoginCookie| l.iter().any(|x| x.name == c.name && x.value == c.value);
    if after.iter().any(|c| holds(&before, c) && !holds(&login, c)) {
        return Err("the old login is still there".into());
    }
    Ok(())
}

pub async fn login_in(webview: &tauri::Webview) -> Result<Vec<LoginCookie>, String> {
    native::with_core(webview, native::read).await
}

#[cfg(not(windows))]
mod native {
    use super::LoginCookie;
    type Reply<T> = tokio::sync::oneshot::Sender<Result<T, String>>;

    pub async fn with_core<T>(_: &tauri::Webview, _: impl FnOnce(&(), Reply<T>) -> Result<(), String>) -> Result<T, String> {
        Err("only available on Windows".into())
    }
    pub fn read(_: &(), _: Reply<Vec<LoginCookie>>) -> Result<(), String> {
        Ok(())
    }
    pub fn replace(_: &(), _: Vec<LoginCookie>, _: Reply<()>) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(windows)]
mod native {
    use super::{LoginCookie, LOGIN, SITE};
    use tokio::sync::oneshot::Sender;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2Cookie, ICoreWebView2CookieList, ICoreWebView2CookieManager, ICoreWebView2_2,
        COREWEBVIEW2_COOKIE_SAME_SITE_KIND,
    };
    use webview2_com::{take_pwstr, GetCookiesCompletedHandler};
    use windows_core::{Interface, Result as WinResult, HSTRING, PWSTR};

    type Reply<T> = Sender<Result<T, String>>;

    /// Run `f` with the webview's core on its (main) thread and wait for its answer
    pub async fn with_core<T: Send + 'static>(
        webview: &tauri::Webview,
        f: impl FnOnce(&ICoreWebView2, Reply<T>) -> WinResult<()> + Send + 'static,
    ) -> Result<T, String> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        webview
            .with_webview(move |pw| {
                let done = unsafe { pw.controller().CoreWebView2() }.and_then(|core| f(&core, tx));
                if let Err(e) = done {
                    eprintln!("[PoeSession] cookies unavailable: {}", e);
                }
            })
            .map_err(|e| e.to_string())?;
        match tokio::time::timeout(std::time::Duration::from_secs(5), rx).await {
            Ok(Ok(answer)) => answer,
            _ => Err("the browser profile's cookies aren't available".into()),
        }
    }

    pub fn read(core: &ICoreWebView2, tx: Reply<Vec<LoginCookie>>) -> WinResult<()> {
        login_cookies(core, tx, |_, found| unsafe { found.iter().map(|c| from_native(c)).collect() })
    }

    pub fn replace(core: &ICoreWebView2, login: Vec<LoginCookie>, tx: Reply<()>) -> WinResult<()> {
        login_cookies(core, tx, move |manager, found| unsafe {
            // The cookies themselves, so their domain and path always match
            for old in &found {
                manager.DeleteCookie(old)?;
            }
            for new in &login {
                manager.AddOrUpdateCookie(&to_native(manager, new)?)?;
            }
            Ok(())
        })
    }

    /// Hand the profile's login cookies to `f`, and its answer to `tx`
    fn login_cookies<T: 'static>(
        core: &ICoreWebView2,
        tx: Reply<T>,
        f: impl FnOnce(&ICoreWebView2CookieManager, Vec<ICoreWebView2Cookie>) -> WinResult<T> + 'static,
    ) -> WinResult<()> {
        let manager = unsafe { core.cast::<ICoreWebView2_2>()?.CookieManager()? };
        let handler_manager = manager.clone();
        let handler = GetCookiesCompletedHandler::create(Box::new(move |res, list: Option<ICoreWebView2CookieList>| {
            let answer = res.and_then(|_| unsafe { pick(list) }).and_then(|found| f(&handler_manager, found));
            let _ = tx.send(answer.map_err(|e| e.to_string()));
            Ok(())
        }));
        unsafe { manager.GetCookies(&HSTRING::from(SITE), &handler) }
    }

    unsafe fn pick(list: Option<ICoreWebView2CookieList>) -> WinResult<Vec<ICoreWebView2Cookie>> {
        let mut out = Vec::new();
        if let Some(list) = list {
            let mut count = 0;
            list.Count(&mut count)?;
            for i in 0..count {
                let cookie = list.GetValueAtIndex(i)?;
                let mut name = PWSTR::null();
                cookie.Name(&mut name)?;
                if LOGIN.contains(&take_pwstr(name).as_str()) {
                    out.push(cookie);
                }
            }
        }
        Ok(out)
    }

    unsafe fn from_native(c: &ICoreWebView2Cookie) -> WinResult<LoginCookie> {
        let (mut name, mut value, mut domain, mut path) = (PWSTR::null(), PWSTR::null(), PWSTR::null(), PWSTR::null());
        c.Name(&mut name)?;
        c.Value(&mut value)?;
        c.Domain(&mut domain)?;
        c.Path(&mut path)?;
        let (mut session, mut secure, mut http_only) = (false.into(), false.into(), false.into());
        c.IsSession(&mut session)?;
        c.IsSecure(&mut secure)?;
        c.IsHttpOnly(&mut http_only)?;
        let mut expires = 0.0;
        c.Expires(&mut expires)?;
        let mut same_site = COREWEBVIEW2_COOKIE_SAME_SITE_KIND(0);
        c.SameSite(&mut same_site)?;
        Ok(LoginCookie {
            name: take_pwstr(name),
            value: take_pwstr(value),
            domain: take_pwstr(domain),
            path: take_pwstr(path),
            expires: (!session.as_bool() && expires > 0.0).then_some(expires),
            secure: secure.as_bool(),
            http_only: http_only.as_bool(),
            same_site: same_site.0,
        })
    }

    unsafe fn to_native(manager: &ICoreWebView2CookieManager, c: &LoginCookie) -> WinResult<ICoreWebView2Cookie> {
        let h = |s: &str| HSTRING::from(s);
        let cookie = manager.CreateCookie(&h(&c.name), &h(&c.value), &h(&c.domain), &h(&c.path))?;
        if let Some(expires) = c.expires {
            cookie.SetExpires(expires)?;
        }
        cookie.SetIsSecure(c.secure)?;
        cookie.SetIsHttpOnly(c.http_only)?;
        cookie.SetSameSite(COREWEBVIEW2_COOKIE_SAME_SITE_KIND(c.same_site))?;
        Ok(cookie)
    }
}

/// Session candidates: the Trade Site login, then the saved POESESSID (no duplicates)
pub fn candidates(app: &AppHandle) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(s) = trade_site_session(app) {
        out.push(s);
    }
    if let Some(s) = config_service::get_poe_session_id() {
        let s = s.trim().to_string();
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller, ICoreWebView2Environment,
        ICoreWebView2_2,
    };
    use webview2_com::{CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler};
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, PeekMessageW, MSG, PM_REMOVE};
    use windows_core::{Interface, HSTRING, PCWSTR};

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *const std::ffi::c_void, flags: u32) -> i32;
    }

    fn cookie(name: &str, value: &str, domain: &str) -> LoginCookie {
        LoginCookie {
            name: name.into(),
            value: value.into(),
            domain: domain.into(),
            path: "/".into(),
            // Within the 400 days browsers allow
            expires: Some((chrono::Utc::now().timestamp() + 30 * 86_400) as f64),
            secure: true,
            http_only: true,
            same_site: 1,
        }
    }

    #[test]
    fn the_token_alone_or_an_other_session_isnt_the_same_login() {
        let (s1, s2, t) = (cookie("POESESSID", "a", "d"), cookie("POESESSID", "b", "d"), cookie("POETOKEN", "x", "d"));
        let newer = cookie("POETOKEN", "y", "d");
        assert!(same_login(&[s1.clone(), newer], &[s1.clone(), t.clone()]), "each profile renews its own token");
        assert!(!same_login(&[s1.clone()], &[s1.clone(), t.clone()]), "the token is missing");
        assert!(!same_login(&[s2, t.clone()], &[s1, t]));
    }

    /// Wait for a WebView2 callback (they arrive as window messages)
    fn pump<T>(mut rx: tokio::sync::oneshot::Receiver<T>) -> T {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            if let Ok(v) = rx.try_recv() {
                return v;
            }
            assert!(std::time::Instant::now() < until, "WebView2 didn't answer");
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// The real WebView2 with made-up cookies in a throwaway profile (no page is
    /// loaded): `cargo test real_webview2_login -- --ignored`
    #[test]
    #[ignore]
    fn real_webview2_login_is_copied_and_removed() {
        let dir = std::env::temp_dir().join(format!("agora-cookie-test-{}", std::process::id()));
        let read = |core: &ICoreWebView2| {
            let (tx, rx) = tokio::sync::oneshot::channel();
            native::read(core, tx).unwrap();
            pump(rx).unwrap()
        };
        let replace = |core: &ICoreWebView2, login: Vec<LoginCookie>| {
            let (tx, rx) = tokio::sync::oneshot::channel();
            native::replace(core, login, tx).unwrap();
            pump(rx).unwrap()
        };
        unsafe {
            CoInitializeEx(std::ptr::null(), 2);
            let (tx, rx) = tokio::sync::oneshot::channel::<Option<ICoreWebView2Environment>>();
            let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |_, env| {
                let _ = tx.send(env);
                Ok(())
            }));
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &HSTRING::from(dir.as_os_str()), None, &done).unwrap();
            let env = pump(rx).expect("environment");
            let (tx, rx) = tokio::sync::oneshot::channel::<Option<ICoreWebView2Controller>>();
            let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |_, c| {
                let _ = tx.send(c);
                Ok(())
            }));
            // HWND_MESSAGE: no window on screen
            env.CreateCoreWebView2Controller(std::mem::transmute(-3isize), &done).unwrap();
            let controller = pump(rx).expect("controller");
            let core = controller.CoreWebView2().unwrap();

            // Cloudflare's pass must survive everything below
            let manager = core.cast::<ICoreWebView2_2>().unwrap().CookieManager().unwrap();
            let h = |s: &str| HSTRING::from(s);
            let pass = manager.CreateCookie(&h("cf_clearance"), &h("pass"), &h(".pathofexile.com"), &h("/")).unwrap();
            pass.SetExpires((chrono::Utc::now().timestamp() + 86_400) as f64).unwrap();
            manager.AddOrUpdateCookie(&pass).unwrap();

            // One on the whole site, one on www only: both are the login
            let old = vec![cookie("POESESSID", "one", ".pathofexile.com"), cookie("POETOKEN", "two", "www.pathofexile.com")];
            replace(&core, old.clone());
            let got = read(&core);
            assert_eq!(got.len(), 2);
            for c in &old {
                let g = got.iter().find(|g| g.name == c.name).unwrap();
                assert!(g.value == c.value);
                assert_eq!((&g.domain, &g.path), (&c.domain, &c.path));
                assert_eq!((g.expires, g.secure, g.http_only, g.same_site), (c.expires, true, true, c.same_site));
            }

            replace(&core, vec![cookie("POESESSID", "three", ".pathofexile.com")]);
            let got = read(&core);
            assert!(got.len() == 1 && got[0].value == "three", "the old login is replaced, token included");

            replace(&core, old);
            replace(&core, Vec::new());
            assert!(read(&core).is_empty(), "signed out");

            let (tx, rx) = tokio::sync::oneshot::channel();
            let list = webview2_com::GetCookiesCompletedHandler::create(Box::new(
                move |_, l: Option<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CookieList>| {
                    let mut n = 0;
                    if let Some(l) = l {
                        l.Count(&mut n)?;
                    }
                    let _ = tx.send(n);
                    Ok(())
                },
            ));
            manager.GetCookies(&h(SITE), &list).unwrap();
            assert_eq!(pump(rx), 1, "only Cloudflare's pass is left");
            controller.Close().unwrap();
        }
        // WebView2 lets go of its profile a moment after closing
        for _ in 0..50 {
            if std::fs::remove_dir_all(&dir).is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}
