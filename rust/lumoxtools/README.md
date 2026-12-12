# lumoxtools（Rust 服务端 SDK）

LumoxTools 混合型应用（页面 + API）的 **Rust 服务端 SDK**：第三方「服务端」用 `app_secret` 反向签名调用平台开放接口，完成 SSO 换票、令牌续期、积分扣除。

> ⚠️ `app_secret` 是服务端签名密钥，只能放在你的后端（环境变量 / 密钥管理），绝不能下发到浏览器。

## 安装

```toml
[dependencies]
lumoxtools = "1.0.1"
```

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

## 错误处理

接口返回非 200 时，返回 `lumox::Error`（带 `code` 字段），可按错误码分支：

| code | 含义 |
|---|---|
| `40020` | 用户积分不足（充值后可用原 ref_id 重试） |
| `40076` | SSO 票据无效 / 已使用 / 已过期 |
| `40077` | 反向签名验签失败（检查 app_secret、时间戳、nonce） |
| `40078` | identity 已过期（用 refresh_ticket 调 refresh 续期） |
| `40079` | refresh_ticket 无效 / 已过期（需用户重新从 Lumox 进入） |

## 反向签名

```
bodySum   = sha256_hex(请求体原文)
payload   = nonce + "." + requestId + "." + timestamp + "." + path + "." + bodySum
signature = hmac_sha256_hex(app_secret, payload)
```

请求头：`X-Lumox-App`、`X-Lumox-Nonce`（16 位随机）、`X-Lumox-Request-Id`、`X-Lumox-Timestamp`、`X-Lumox-Signature`。

## License

MIT
