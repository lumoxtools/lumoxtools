# lumoxtools（Rust SDK）

LumoxTools 的 **Rust SDK**，分两套，用途与鉴权方式不同：

| SDK | 用途 | 鉴权方式 |
| --- | --- | --- |
| **服务端 SDK** | 混合型应用（第三方「服务端」） | `app_secret` 反向签名 |
| **统一网关 SDK** | 调用上架应用（用户侧） | Access Token（`x-lumoxtools-apikey`） |

## 安装

```toml
[dependencies]
lumoxtools = "1.0.4"
```

---

# 一、服务端 SDK（混合型应用）

第三方「服务端」用 `app_secret` 反向签名调用平台 `/open/*` 接口，完成 SSO 换票、令牌续期、积分扣除。

> ⚠️ `app_secret` 是服务端签名密钥，只能放在你的后端（环境变量 / 密钥管理），绝不能下发到浏览器。

## 快速开始

```rust
use lumoxtools::Client;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let c = Client::new("my-app", &std::env::var("LUMOX_APP_SECRET")?, "https://api.lumoxtools.com");

    // 1) SSO 换票
    let r = c.exchange(ticket)?;
    // r.identity / r.balance / r.refresh_ticket

    // 2) 积分扣除（ref_id 幂等）
    let d = c.deduct(&r.identity, 2, "task_9f3a2c71e0", "查看详情")?;
    // d.balance

    // 3) 令牌续期（identity 过期 40078 时）
    let n = c.refresh(&r.refresh_ticket)?;
    let _ = n;
    Ok(())
}
```

## API

- `Client::new(app, app_secret, api_base) -> Client` — 创建客户端（`api_base` 留空默认 `https://api.lumoxtools.com`）；
- `exchange(ticket) -> Result<ExchangeResult, _>` — 换票；
- `refresh(refresh_ticket) -> Result<ExchangeResult, _>` — 续期；
- `deduct(identity, credits, ref_id, remark) -> Result<DeductResult, _>` — 扣积分；
- `sign_open_request(path, body) -> Vec<(&str, String)>` — 底层反向签名。

## 反向签名

```
bodySum   = sha256_hex(请求体原文)
payload   = nonce + "." + requestId + "." + timestamp + "." + path + "." + bodySum
signature = hmac_sha256_hex(app_secret, payload)
```

请求头：`X-Lumox-App`、`X-Lumox-Nonce`（16 位随机）、`X-Lumox-Request-Id`、`X-Lumox-Timestamp`、`X-Lumox-Signature`。

## 错误处理

接口返回非 200 时，返回 `lumox::Error`（带 `code` 字段），可按错误码分支：

| code | 含义 |
|---|---|
| `40020` | 用户积分不足（充值后可用原 ref_id 重试） |
| `40076` | SSO 票据无效 / 已使用 / 已过期 |
| `40077` | 反向签名验签失败（检查 app_secret、时间戳、nonce） |
| `40078` | identity 已过期（用 refresh_ticket 调 refresh 续期） |
| `40079` | refresh_ticket 无效 / 已过期（需用户重新从 Lumox 进入） |

---

# 二、统一网关 SDK（用户侧）

用 Access Token 调用上架应用（自研 + 第三方纯 API），统一走网关 `/api/v1/apps/{code}/{sub_path}`：

```http
{METHOD} /api/v1/apps/{code}/{sub_path}?{query}
x-lumoxtools-apikey: <access_token>
```

## 快速开始

```rust
use lumoxtools::AppClient;

let app = AppClient::new("lmx_xxx", "https://api.lumoxtools.com");

// GET 调用
let r = app.call("yt-downloader", "GET", "/get_available_quality/abc123", "x=1", &[], "")?;
// r.status / r.body / r.cost / r.balance / r.request_id

// POST 调用
let p = app.post("some-app", "/tasks", "", b"{\"a\":1}", "application/json")?;
```

## API

- `AppClient::new(api_key, api_base) -> AppClient` — 创建网关客户端（api_key 为 Access Token）；
- `call(code, method, sub_path, raw_query, body, content_type) -> Result<AppResult, _>` — 通用调用，method/sub_path/query/body 全透传（支持任意 HTTP 方法）；
- 便捷方法：`get(code, sub_path, raw_query)`、`post / put / patch(code, sub_path, raw_query, body, content_type)`、`delete(code, sub_path, raw_query)`；
- 返回 `AppResult`：`status`（应用状态码）、`body`（应用响应原文）、`cost` / `balance` / `request_id`（积分信息头）。

## 示例：调用自研 YouTube 下载器

自研应用编码为 `youtube-downloader`，统一走 `/api/v1/apps/youtube-downloader/*`（解析/探测免费，首次成功下载扣 5 积分，缓存有效期内重复下载免费）：

```rust
use lumoxtools::AppClient;

let app = AppClient::new("lmx_xxx", "https://api.lumoxtools.com");

// 1) 解析视频信息（免费）：videos[] / audios[] 中 id、quality 均为 string，bitrate、size 为 number
let info = app.get("youtube-downloader", "/video/info", "url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DdQw4w9WgXcQ")?;

// 2) 创建下载：quality_id 取上一步 videos[].id（如 "137"）
let body = br#"{"url":"https://www.youtube.com/watch?v=dQw4w9WgXcQ","type":"video","quality_id":"137"}"#;
let dl = app.post("youtube-downloader", "/download", "", body, "application/json")?;
// 若返回的 audio_file 非空，表示音视频分轨，需同时下载 audio_file 并用 FFmpeg 合并
```

---

## License

MIT
