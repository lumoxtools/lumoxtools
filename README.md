# LumoxTools SDK

本仓库提供 LumoxTools 的**多语言 SDK**（Go / Node.js / Rust），分两套，用途与鉴权方式不同：

| SDK | 用途 | 鉴权方式 |
| --- | --- | --- |
| **服务端 SDK** | 混合型应用（第三方「服务端」） | `app_secret` 反向签名 |
| **统一网关 SDK** | 调用上架应用（用户侧） | Access Token（`x-lumoxtools-apikey`） |

支持语言与目录：

| 语言 | 目录 | 安装 |
| --- | --- | --- |
| Go | 根目录 | `go get github.com/lumoxtools/lumoxtools` |
| Node.js | [`nodejs/lumoxtools/`](nodejs/lumoxtools/README.md) | `npm install lumoxtools`（Node.js >= 18） |
| Rust | [`rust/lumoxtools/`](rust/lumoxtools/README.md) | `lumoxtools = "1.0.4"` |

---

# 一、服务端 SDK（混合型应用）

第三方「服务端」用 `app_secret` 反向签名调用平台 `/open/*` 接口，完成 SSO 换票、令牌续期、积分扣除。

> ⚠️ `app_secret` 是服务端签名密钥，只能放在你的后端（环境变量 / 密钥管理），绝不能下发到浏览器或客户端。

## 功能

- **SSO 换票**：一次性 `ticket` 换 `identity` + `balance` + `refresh_ticket`；
- **令牌续期**：`refresh_ticket` 换新的一对（滑动续期，服务端自闭环）；
- **积分扣除**：`identity` + `credits` + `ref_id`（幂等）+ `remark`。

## 快速开始

### Go

```go
package main

import (
    "log"
    "os"

    lumox "github.com/lumoxtools/lumoxtools"
)

func main() {
    c := lumox.New("my-app", os.Getenv("LUMOX_APP_SECRET"), "https://api.lumoxtools.com")

    // 1) SSO 换票
    r, err := c.Exchange(ticket)
    if err != nil { log.Fatal(err) }
    // r.Identity / r.Balance / r.RefreshTicket

    // 2) 积分扣除（ref_id 幂等）
    d, err := c.Deduct(r.Identity, 2, "task_9f3a2c71e0", "查看详情")
    if err != nil { log.Fatal(err) }
    // d.Balance

    // 3) 令牌续期（identity 过期 40078 时）
    n, err := c.Refresh(r.RefreshTicket)
    if err != nil { log.Fatal(err) }
}
```

### Node.js

```js
const { init } = require("lumoxtools");

const lumox = init({
  app: "my-app",                            // 应用编码
  appSecret: process.env.LUMOX_APP_SECRET,  // 签名密钥（仅服务端持有）
  apiBase: "https://api.lumoxtools.com",    // 可选，默认 https://api.lumoxtools.com
});

const r = await lumox.exchange(ticket);       // { identity, balance, refresh_ticket }
const d = await lumox.deduct(r.identity, 2, "task_9f3a2c71e0", "查看详情"); // { balance }
const n = await lumox.refresh(r.refresh_ticket); // { identity, balance, refresh_ticket }
```

### Rust

```rust
use lumoxtools::Client;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let c = Client::new("my-app", &std::env::var("LUMOX_APP_SECRET")?, "https://api.lumoxtools.com");

    let r = c.exchange(ticket)?;                                   // { identity, balance, refresh_ticket }
    let d = c.deduct(&r.identity, 2, "task_9f3a2c71e0", "查看详情")?; // { balance }
    let n = c.refresh(&r.refresh_ticket)?;                         // { identity, balance, refresh_ticket }
    let _ = n;
    Ok(())
}
```

## API（Go）

- `New(app, appSecret, apiBase string) *Client` — 创建客户端（`apiBase` 留空默认 `https://api.lumoxtools.com`）；
- `(*Client).Exchange(ticket string) (*ExchangeResult, error)` — 换票；
- `(*Client).Refresh(refreshTicket string) (*ExchangeResult, error)` — 续期；
- `(*Client).Deduct(identity string, credits int64, refID, remark string) (*DeductResult, error)` — 扣积分；
- `(*Client).SignOpenRequest(path string, body []byte) map[string]string` — 底层反向签名。

## 反向签名

所有 `/open/*` 接口统一反向签名鉴权（三种语言实现一致）：

```
bodySum   = sha256_hex(请求体原文)
payload   = nonce + "." + requestId + "." + timestamp + "." + path + "." + bodySum
signature = hmac_sha256_hex(app_secret, payload)
```

请求头：`X-Lumox-App`、`X-Lumox-Nonce`（16 位随机）、`X-Lumox-Request-Id`、`X-Lumox-Timestamp`、`X-Lumox-Signature`。

## 错误处理

接口返回非 200 时，SDK 返回带 `code` 字段的错误（Go / Rust 为 `lumox.Error`，Node.js 抛出带 `code` 字段的 `Error`），可按错误码分支：

| code    | 含义                                                    |
| ------- | ------------------------------------------------------- |
| `40020` | 用户积分不足（充值后可用原 ref_id 重试）                |
| `40076` | SSO 票据无效 / 已使用 / 已过期                          |
| `40077` | 反向签名验签失败（检查 app_secret、时间戳、nonce）      |
| `40078` | identity 已过期（用 refresh_ticket 调 Refresh 续期）    |
| `40079` | refresh_ticket 无效 / 已过期（需用户重新从 Lumox 进入） |

---

# 二、统一网关 SDK（用户侧）

用 Access Token 调用上架应用（自研 + 第三方纯 API），统一走网关 `/api/v1/apps/{code}/{sub_path}`：

```http
{METHOD} /api/v1/apps/{code}/{sub_path}?{query}
x-lumoxtools-apikey: <access_token>
X-Content-Type: application/json   # POST 时声明请求体格式（可选）
```

## 快速开始

### Go

```go
app := lumox.NewAppClient("lmx_xxx", "https://api.lumoxtools.com")

res, err := app.Call("yt-downloader", "GET", "/get_available_quality/abc123", "x=1", nil, "")
// res.Status / res.Body / res.Cost / res.Balance / res.RequestID
```

### Node.js

```js
const { initApp } = require("lumoxtools");
const app = initApp({ apiKey: "lmx_xxx", apiBase: "https://api.lumoxtools.com" });

const r = await app.call("yt-downloader", "GET", "/get_available_quality/abc123", "x=1");
// { status, contentType, body, cost, balance, requestId }
```

### Rust

```rust
let app = lumoxtools::AppClient::new("lmx_xxx", "https://api.lumoxtools.com");

let r = app.call("yt-downloader", "GET", "/get_available_quality/abc123", "x=1", &[], "")?;
// r.status / r.body / r.cost / r.balance / r.request_id
```

## API（Go）

- `NewAppClient(apiKey, apiBase string) *AppClient` — 创建网关客户端（apiKey 为 Access Token）；
- `(*AppClient).Call(code, method, subPath, rawQuery string, body []byte, contentType string) (*AppResult, error)` — 通用调用，method 支持任意 HTTP 方法（GET/POST/PUT/PATCH/DELETE…）；
- 便捷方法：
  - `Get(code, subPath, rawQuery string)` — GET 调用；
  - `Post / Put / Patch(code, subPath, rawQuery string, body []byte, contentType string)` — POST / PUT / PATCH 调用；
  - `Delete(code, subPath, rawQuery string, body []byte, contentType string)` — DELETE 调用（无请求体时传 `nil, ""`）。

返回 `AppResult`：`Status`（应用状态码）、`ContentType`、`Body`（应用响应原文）、`Cost`（本次消耗积分）、`Balance`（消耗后余额）、`RequestID`（调用 ID，对账/幂等）。

## 示例：调用自研 YouTube 下载器

自研应用编码为 `youtube-downloader`，统一走 `/api/v1/apps/youtube-downloader/*`（解析/探测免费，首次成功下载扣 5 积分，缓存有效期内重复下载免费）：

### Go

```go
app := lumox.NewAppClient("lmx_xxx", "https://api.lumoxtools.com")

// 1) 解析视频信息（免费）：返回 videos[] / audios[]，其中 id、quality 均为 string，bitrate、size 为 number
info, err := app.Get("youtube-downloader", "/video/info", "url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DdQw4w9WgXcQ")

// 2) 创建下载：quality_id 取上一步 videos[].id（如 "137"）
body := []byte(`{"url":"https://www.youtube.com/watch?v=dQw4w9WgXcQ","type":"video","quality_id":"137"}`)
dl, err := app.Post("youtube-downloader", "/download", "", body, "application/json")
// 若返回的 audio_file 非空，表示音视频分轨，需同时下载 audio_file 并用 FFmpeg 合并
```

### Node.js

```js
const app = initApp({ apiKey: "lmx_xxx", apiBase: "https://api.lumoxtools.com" });

// 1) 解析视频信息（免费）
const info = await app.get("youtube-downloader", "/video/info", "url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DdQw4w9WgXcQ");

// 2) 创建下载：quality_id 取上一步 videos[].id
const dl = await app.post(
  "youtube-downloader",
  "/download",
  "",
  JSON.stringify({ url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ", type: "video", quality_id: "137" }),
  "application/json"
);
```

### Rust

```rust
let app = lumoxtools::AppClient::new("lmx_xxx", "https://api.lumoxtools.com");

// 1) 解析视频信息（免费）
let info = app.get("youtube-downloader", "/video/info", "url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DdQw4w9WgXcQ")?;

// 2) 创建下载：quality_id 取上一步 videos[].id
let body = br#"{"url":"https://www.youtube.com/watch?v=dQw4w9WgXcQ","type":"video","quality_id":"137"}"#;
let dl = app.post("youtube-downloader", "/download", "", body, "application/json")?;
```

完整字段与 `probe` 就绪轮询说明见平台「开放 API 文档」。

---

## 发布

各 SDK 版本分别由 `nodejs/lumoxtools/package.json` 与 `rust/lumoxtools/Cargo.toml` 管理；Go 版通过 `go get` 引入。发布前校验与发布到 npm / crates.io：

```bash
make check          # node 语法 / cargo check
make publish-node   # 发布 Node.js SDK 到 npm（需先 npm login）
make publish-rust   # 发布 Rust SDK 到 crates.io（需先 cargo login）
make publish        # 全部执行
```

## License

MIT
