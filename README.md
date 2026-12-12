# lumoxtools — LumoxTools 服务端 SDK

LumoxTools 混合型应用（页面 + API）的**多语言服务端 SDK**：第三方「服务端」用 `app_secret` 反向签名调用平台开放接口，完成 SSO 换票、令牌续期、积分扣除。

> ⚠️ `app_secret` 是服务端签名密钥，只能放在你的后端（环境变量 / 密钥管理），绝不能下发到浏览器或客户端。

支持语言：

| 语言 | 目录 | 包名 / 模块 | 安装 |
| --- | --- | --- | --- |
| Go | 根目录 | `github.com/lumoxtools/lumoxtools` | `go get github.com/lumoxtools/lumoxtools` |
| Node.js | [`nodejs/lumoxtools/`](nodejs/lumoxtools/README.md) | `lumoxtools` | `npm install lumoxtools`（需 Node.js >= 18） |
| Rust | [`rust/lumoxtools/`](rust/lumoxtools/README.md) | `lumoxtools` | `lumoxtools = "0.1"` |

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
    c := lumox.New("my-app", os.Getenv("LUMOX_APP_SECRET"), "https://www.lumoxtools.com")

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
    _ = n
}
```

### Node.js

```js
const { init } = require("lumoxtools");

const lumox = init({
  app: "my-app",                            // 应用编码
  appSecret: process.env.LUMOX_APP_SECRET,  // 签名密钥（仅服务端持有）
  apiBase: "https://www.lumoxtools.com",    // 可选，默认 https://www.lumoxtools.com
});

const r = await lumox.exchange(ticket);       // { identity, balance, refresh_ticket }
const d = await lumox.deduct(r.identity, 2, "task_9f3a2c71e0", "查看详情"); // { balance }
const n = await lumox.refresh(r.refresh_ticket); // { identity, balance, refresh_ticket }
```

### Rust

```rust
use lumoxtools::Client;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let c = Client::new("my-app", &std::env::var("LUMOX_APP_SECRET")?, "https://www.lumoxtools.com");

    let r = c.exchange(ticket)?;                                   // { identity, balance, refresh_ticket }
    let d = c.deduct(&r.identity, 2, "task_9f3a2c71e0", "查看详情")?; // { balance }
    let n = c.refresh(&r.refresh_ticket)?;                         // { identity, balance, refresh_ticket }
    let _ = n;
    Ok(())
}
```

各语言详细 API 见对应目录的 README（Go 见下方 [Go API](#go-api)）。

## Go API

- `New(app, appSecret, apiBase string) *Client` — 创建客户端（`apiBase` 留空默认 `https://www.lumoxtools.com`）；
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
