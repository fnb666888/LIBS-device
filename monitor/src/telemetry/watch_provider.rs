//! Local desktop settings only. No returned structure contains the provider credential.
use super::*;
use crate::config::S2;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Provider {
    pub config: S2,
    pub auto: bool,
    protected: Vec<u8>,
}
#[derive(Deserialize)]
pub(super) struct Edit {
    endpoint: String,
    model: String,
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    allow_data_send: bool,
    #[serde(default)]
    auto: bool,
    action: String,
}

#[cfg(windows)]
fn protect(input: &[u8], seal: bool) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let blob = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // Machine binding supports the non-interactive S4U service. The installation folder is ACL restricted.
    let ok = unsafe {
        if seal {
            CryptProtectData(
                &blob,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &blob,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
    };
    if ok == 0 || out.pbData.is_null() {
        return Err("无法使用 Windows 数据保护服务处理密钥".into());
    }
    // SAFETY: DPAPI returned cbData readable bytes, allocated with LocalAlloc.
    let bytes = unsafe {
        let b = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        b
    };
    Ok(bytes)
}
#[cfg(not(windows))]
fn protect(_: &[u8], _: bool) -> Result<Vec<u8>> {
    Err("非 Windows 服务请使用配置文件和环境变量".into())
}
impl Provider {
    pub fn load(dir: &Path, cfg: &Config) -> Result<Self> {
        let path = dir.join("provider.json");
        if path.exists() {
            read(&path)
        } else {
            Ok(Self {
                config: cfg.s2.clone(),
                auto: true,
                protected: vec![],
            })
        }
    }
    fn secret(&self, w: &Watch) -> Result<String> {
        if self.protected.is_empty() {
            if self.config.endpoint != w.cfg.s2.endpoint {
                return Err("新地址需单独提供密钥".into());
            }
            return crate::s2::key(&w.cfg.data_dir()).ok_or_else(|| "尚未配置模型 API Key".into());
        }
        String::from_utf8(protect(&self.protected, false)?).map_err(|_| "密钥不可用".into())
    }
    pub fn ready(&self, w: &Watch) -> Result<String> {
        if !self.config.enabled || !self.config.allow_data_send {
            return Err("模型分析未启用".into());
        }
        self.secret(w)
    }
    fn public(&self, w: &Watch) -> Value {
        json!({"enabled":self.config.enabled,"model":self.config.model,"endpoint":self.config.endpoint,"auto":self.auto,"allow_data_send":self.config.allow_data_send,"key_configured":self.secret(w).is_ok()})
    }
}
fn endpoint(input: &str) -> Result<String> {
    let url = reqwest::Url::parse(input.trim()).map_err(|_| "请输入完整 API 地址")?;
    if url.scheme() != "https"
        && !(url.scheme() == "http"
            && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")))
    {
        return Err("云端 API 需要 HTTPS；本地模型可用回环 HTTP".into());
    }
    if url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("地址不能包含密钥、查询参数或片段".into());
    }
    let mut base = url.as_str().trim_end_matches('/').to_owned();
    if !base.ends_with("/chat/completions") {
        base.push_str("/chat/completions")
    }
    Ok(base)
}
pub(super) async fn settings(State(w): State<Shared>) -> Api {
    Ok(Json(w.provider().public(&w)))
}
pub(super) async fn edit(State(w): State<Shared>, Json(b): Json<Edit>) -> Api {
    let _lock = w.edit_provider.lock().await;
    let mut p = w.provider();
    let bad = |s: String| (StatusCode::BAD_REQUEST, s);
    if b.action == "disable" {
        p.config.enabled = false;
        p.config.allow_data_send = false;
        p.auto = false;
    } else {
        if !matches!(b.action.as_str(), "test" | "save") {
            return Err(bad("无效操作".into()));
        }
        let url = endpoint(&b.endpoint).map_err(bad)?;
        if b.model.trim().is_empty() || b.model.len() > 128 {
            return Err(bad("请填写服务商提供的模型 ID".into()));
        }
        let key = if b.api_key.trim().is_empty() {
            if p.config.endpoint != url {
                return Err(bad("修改 API 地址后请重新填写对应密钥".into()));
            }
            p.secret(&w).map_err(bad)?
        } else {
            b.api_key.trim().to_owned()
        };
        if key.len() > 4096 || !key.bytes().all(|v| v.is_ascii_graphic()) {
            return Err(bad("密钥格式无效".into()));
        }
        p.config.endpoint = url;
        p.config.model = b.model.trim().to_owned();
        if b.action == "test" {
            let rows = vec![("probe".to_owned(), "连接测试，无设备数据。".to_owned())];
            let (answer, _, _) =
                crate::s2::ask(&p.config, &key, "仅回复连接成功，引用 probe。", &rows)
                    .await
                    .map_err(|e| (StatusCode::BAD_GATEWAY, e))?;
            if answer.is_empty() {
                return Err(bad("接口有响应，但返回结果未通过证据格式验证".into()));
            }
            return Ok(Json(
                json!({"ok":true,"model":p.config.model,"tested":true}),
            ));
        }
        if !b.allow_data_send {
            return Err(bad("启用前须选择允许发送设备诊断证据".into()));
        }
        p.config.enabled = true;
        p.config.allow_data_send = true;
        p.auto = b.auto;
        p.protected = protect(key.as_bytes(), true).map_err(bad)?;
    }
    save(&w.dir.join("provider.json"), &p).map_err(io)?;
    *w.provider.write().unwrap_or_else(|e| e.into_inner()) = p.clone();
    w.wake.notify_one();
    Ok(Json(p.public(&w)))
}
