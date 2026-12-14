//! lumoxtools — LumoxTools 混合型应用服务端 SDK（Rust）。
//!
//! 第三方「服务端」用 app_secret 反向签名调用平台 /open/* 接口：
//!   - sso/exchange  一次性 ticket 换 identity + balance + refresh_ticket
//!   - sso/refresh   refresh_ticket 换新 identity + 新 refresh_ticket（滑动续期）
//!   - deduct        积分扣除（identity + credits + ref_id + remark，ref_id 幂等）
//!
//! 反向签名：payload = nonce.requestId.timestamp.path.sha256(body)
//!           signature = HMAC-SHA256(app_secret, payload)

use hmac::{Hmac, KeyInit, Mac};
use rand::RngExt;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

type HmacSha256 = Hmac<Sha256>;

/// 平台业务错误（含 code）
#[derive(Debug, Clone)]
pub struct Error {
    pub code: i64,
    pub msg: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "lumox: code={} msg={}", self.code, self.msg)
    }
}

impl std::error::Error for Error {}

/// sso/exchange 与 sso/refresh 的响应
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExchangeResult {
    /// 用户唯一标识（5 分钟有效）
    pub identity: String,
    /// 用户积分余额
    pub balance: i64,
    /// 续期票据（10 分钟有效）
    pub refresh_ticket: String,
}

/// 积分扣除结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeductResult {
    pub balance: i64,
    /// ref_id 命中幂等，未重复扣费
    #[serde(default)]
    pub duplicated: bool,
}

/// 服务端客户端
#[derive(Clone)]
pub struct Client {
    app: String,
    app_secret: String,
    api_base: String,
    http: reqwest::blocking::Client,
}

#[derive(Deserialize)]
struct Envelope<T> {
    code: i64,
    msg: String,
    data: Option<T>,
}

impl Client {
    /// 创建客户端（api_base 留空默认 https://api.lumoxtools.com）
    pub fn new(app: &str, app_secret: &str, api_base: &str) -> Self {
        let api_base = if api_base.is_empty() {
            "https://api.lumoxtools.com".to_string()
        } else {
            api_base.trim_end_matches('/').to_string()
        };

        Self {
            app: app.to_string(),
            app_secret: app_secret.to_string(),
            api_base,
            http: reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .expect("build http client"),
        }
    }

    fn now_secs() -> String {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            .to_string()
    }

    fn rand_hex(n: usize) -> String {
        let mut b = vec![0u8; n];
        rand::rng().fill(&mut b);
        hex::encode(b)
    }

    /// 反向签名：为调用平台 /open/* 接口生成 X-Lumox-* 签名头。
    /// path 为完整请求路径原文（如 /api/v1/open/deduct），body 为请求体原文。
    pub fn sign_open_request(&self, path: &str, body: &[u8]) -> Vec<(&'static str, String)> {
        let ts = Self::now_secs();
        let nonce = Self::rand_hex(8); // 16 位随机串
        let rid = format!("lumox_{}", Self::rand_hex(16));
        let body_sum = hex::encode(Sha256::digest(body));
        let payload = format!("{}.{}.{}.{}.{}", nonce, rid, ts, path, body_sum);
        let mut mac = HmacSha256::new_from_slice(self.app_secret.as_bytes()).expect("hmac key");
        mac.update(payload.as_bytes());
        let signature = hex::encode(mac.finalize().into_bytes());
        vec![
            ("X-Lumox-App", self.app.clone()),
            ("X-Lumox-Nonce", nonce),
            ("X-Lumox-Request-Id", rid),
            ("X-Lumox-Timestamp", ts),
            ("X-Lumox-Signature", signature),
        ]
    }

    fn call_open<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T, Box<dyn std::error::Error>> {
        let body = serde_json::to_vec(body)?;
        let mut req = self
            .http
            .post(format!("{}/api/v1/open{}", self.api_base, path));
        for (k, v) in self.sign_open_request(path, &body) {
            req = req.header(k, v);
        }
        let resp = req
            .header("Content-Type", "application/json")
            .body(body)
            .send()?;
        let env: Envelope<T> = resp.json()?;
        if env.code != 200 {
            return Err(Box::new(Error {
                code: env.code,
                msg: env.msg,
            }));
        }

        Ok(env.data.ok_or_else(|| Error {
            code: env.code,
            msg: "empty data".into(),
        })?)
    }

    /// 换票：ticket → identity + balance + refresh_ticket
    pub fn exchange(&self, ticket: &str) -> Result<ExchangeResult, Box<dyn std::error::Error>> {
        self.call_open("/sso/exchange", &serde_json::json!({ "ticket": ticket }))
    }

    /// 续期：refresh_ticket → 新的一对（滑动续期）
    pub fn refresh(
        &self,
        refresh_ticket: &str,
    ) -> Result<ExchangeResult, Box<dyn std::error::Error>> {
        self.call_open(
            "/sso/refresh",
            &serde_json::json!({ "refresh_ticket": refresh_ticket }),
        )
    }

    /// 扣积分：identity + credits + ref_id + remark → balance（ref_id 幂等）
    pub fn deduct(
        &self,
        identity: &str,
        credits: i64,
        ref_id: &str,
        remark: &str,
    ) -> Result<DeductResult, Box<dyn std::error::Error>> {
        self.call_open(
            "/deduct",
            &serde_json::json!({
                "identity": identity,
                "credits": credits,
                "ref_id": ref_id,
                "remark": remark,
            }),
        )
    }
}

/// 统一网关客户端（用户侧）：用 Access Token 调用上架应用（自研 + 第三方纯 API）。
///
/// ```ignore
/// let app = AppClient::new("lmx_xxx", "https://api.lumoxtools.com");
/// let r = app.call("yt-downloader", "GET", "/get_available_quality/abc123", "x=1", &[], "")?;
/// // r.status / r.body / r.cost / r.balance / r.request_id
/// ```
pub struct AppClient {
    api_key: String,
    api_base: String,
    http: reqwest::blocking::Client,
}

/// 网关调用结果：应用响应原文 + 积分信息头。
pub struct AppResult {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    pub cost: i64,
    pub balance: i64,
    pub request_id: String,
}

impl AppClient {
    /// 创建网关客户端（api_key 为 Access Token，api_base 留空默认 https://api.lumoxtools.com）。
    pub fn new(api_key: &str, api_base: &str) -> Self {
        let api_base = if api_base.is_empty() {
            "https://api.lumoxtools.com".to_string()
        } else {
            api_base.trim_end_matches('/').to_string()
        };
        Self {
            api_key: api_key.to_string(),
            api_base,
            http: reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .expect("build http client"),
        }
    }

    /// 调用上架应用：method/sub_path/query/body 全透传。
    /// sub_path 以 / 开头；POST 时 content_type 可声明请求体格式。
    pub fn call(
        &self,
        code: &str,
        method: &str,
        sub_path: &str,
        raw_query: &str,
        body: &[u8],
        content_type: &str,
    ) -> Result<AppResult, Box<dyn std::error::Error>> {
        let sub_path = if sub_path.starts_with('/') {
            sub_path.to_string()
        } else {
            format!("/{sub_path}")
        };
        let mut url = format!("{}/api/v1/apps/{}{}", self.api_base, code, sub_path);
        if !raw_query.is_empty() {
            url = format!("{url}?{raw_query}");
        }
        let m = reqwest::Method::from_bytes(method.to_uppercase().as_bytes())?;
        let mut req = self
            .http
            .request(m, &url)
            .header("x-lumoxtools-apikey", &self.api_key);
        if !content_type.is_empty() {
            req = req.header("X-Content-Type", content_type);
        }
        if !body.is_empty() {
            req = req.body(body.to_vec());
        }

        let resp = req.send()?;
        let status = resp.status().as_u16();
        let content_type = header_str(resp.headers(), "content-type");
        let cost = header_i64(resp.headers(), "x-lumox-cost");
        let balance = header_i64(resp.headers(), "x-lumox-balance");
        let request_id = header_str(resp.headers(), "x-lumox-request-id");
        let body = resp.bytes()?.to_vec();
        Ok(AppResult {
            status,
            content_type,
            body,
            cost,
            balance,
            request_id,
        })
    }

    /// GET 调用（无请求体）。
    pub fn get(
        &self,
        code: &str,
        sub_path: &str,
        raw_query: &str,
    ) -> Result<AppResult, Box<dyn std::error::Error>> {
        self.call(code, "GET", sub_path, raw_query, &[], "")
    }

    /// POST 调用（body 为请求体原文，content_type 声明请求体格式）。
    pub fn post(
        &self,
        code: &str,
        sub_path: &str,
        raw_query: &str,
        body: &[u8],
        content_type: &str,
    ) -> Result<AppResult, Box<dyn std::error::Error>> {
        self.call(code, "POST", sub_path, raw_query, body, content_type)
    }

    /// PUT 调用（body 为请求体原文，content_type 声明请求体格式）。
    pub fn put(
        &self,
        code: &str,
        sub_path: &str,
        raw_query: &str,
        body: &[u8],
        content_type: &str,
    ) -> Result<AppResult, Box<dyn std::error::Error>> {
        self.call(code, "PUT", sub_path, raw_query, body, content_type)
    }

    /// PATCH 调用（body 为请求体原文，content_type 声明请求体格式）。
    pub fn patch(
        &self,
        code: &str,
        sub_path: &str,
        raw_query: &str,
        body: &[u8],
        content_type: &str,
    ) -> Result<AppResult, Box<dyn std::error::Error>> {
        self.call(code, "PATCH", sub_path, raw_query, body, content_type)
    }

    /// DELETE 调用（无请求体）。
    pub fn delete(
        &self,
        code: &str,
        sub_path: &str,
        raw_query: &str,
    ) -> Result<AppResult, Box<dyn std::error::Error>> {
        self.call(code, "DELETE", sub_path, raw_query, &[], "")
    }
}

fn header_str(headers: &reqwest::header::HeaderMap, key: &str) -> String {
    headers
        .get(key)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string()
}

fn header_i64(headers: &reqwest::header::HeaderMap, key: &str) -> i64 {
    headers
        .get(key)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}
