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
        let mut req = self.http.post(format!("{}/api/v1/open{}", self.api_base, path));
        for (k, v) in self.sign_open_request(path, &body) {
            req = req.header(k, v);
        }
        let resp = req
            .header("Content-Type", "application/json")
            .body(body)
            .send()?;

        #[derive(Deserialize)]
        struct Envelope<T> {
            code: i64,
            msg: String,
            data: Option<T>,
        }
        let env: Envelope<T> = resp.json()?;
        if env.code != 200 {
            return Err(Box::new(Error { code: env.code, msg: env.msg }));
        }
        Ok(env.data.ok_or_else(|| Error { code: env.code, msg: "empty data".into() })?)
    }

    /// 换票：ticket → identity + balance + refresh_ticket
    pub fn exchange(&self, ticket: &str) -> Result<ExchangeResult, Box<dyn std::error::Error>> {
        self.call_open("/sso/exchange", &serde_json::json!({ "ticket": ticket }))
    }

    /// 续期：refresh_ticket → 新的一对（滑动续期）
    pub fn refresh(&self, refresh_ticket: &str) -> Result<ExchangeResult, Box<dyn std::error::Error>> {
        self.call_open("/sso/refresh", &serde_json::json!({ "refresh_ticket": refresh_ticket }))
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
