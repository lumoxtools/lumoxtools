/**
 * lumoxtools — LumoxTools 混合型应用服务端 SDK（Node.js）
 *
 * 第三方「服务端」用 app_secret 反向签名调用平台 /open/* 接口：
 *   - POST /api/v1/open/sso/exchange  一次性 ticket 换 identity + balance + refresh_ticket
 *   - POST /api/v1/open/sso/refresh   refresh_ticket 换新 identity + 新 refresh_ticket（滑动续期）
 *   - POST /api/v1/open/deduct        积分扣除（identity + credits + ref_id + remark，ref_id 幂等）
 *
 * 反向签名：payload = nonce.requestId.timestamp.path.sha256(body)
 *           signature = HMAC-SHA256(app_secret, payload)
 *
 * 要求 Node.js >= 18（内置 fetch）。
 *
 * 用法：
 *   const { init } = require("lumoxtools");
 *   const lumox = init({ app: "my-app", appSecret: "xxx", apiBase: "https://api.lumoxtools.com" });
 *   const r = await lumox.exchange(ticket);              // { identity, balance, refresh_ticket }
 *   const n = await lumox.refresh(r.refresh_ticket);     // 新的一对
 *   const d = await lumox.deduct(r.identity, 2, "task_1", "查看详情"); // { balance }
 */
"use strict";

const crypto = require("crypto");

function randHex(n) {
  return crypto.randomBytes(n).toString("hex");
}

function createClient(opts) {
  const app = opts.app;
  const appSecret = opts.appSecret;
  const apiBase = (opts.apiBase || "https://api.lumoxtools.com").replace(/\/+$/, "");

  /**
   * 反向签名：为调用平台 /open/* 接口生成 X-Lumox-* 签名头。
   * path 为完整请求路径原文（如 /api/v1/open/deduct），body 为请求体原文（Buffer/字符串）。
   */
  function signOpenRequest(path, body) {
    const ts = Math.floor(Date.now() / 1000).toString();
    const nonce = randHex(8); // 16 位随机串
    const rid = "lumox_" + randHex(16);
    const bodyBuf = Buffer.isBuffer(body) ? body : Buffer.from(String(body || ""), "utf8");
    const bodySum = crypto.createHash("sha256").update(bodyBuf).digest("hex");
    const payload = [nonce, rid, ts, path, bodySum].join(".");
    const signature = crypto.createHmac("sha256", appSecret).update(payload).digest("hex");
    return {
      "X-Lumox-App": app,
      "X-Lumox-Nonce": nonce,
      "X-Lumox-Request-Id": rid,
      "X-Lumox-Timestamp": ts,
      "X-Lumox-Signature": signature,
    };
  }

  /** 通用调用：POST {apiBase}/api/v1/open/{path}，返回业务 data 字段 */
  async function callOpen(path, reqBody) {
    const body = JSON.stringify(reqBody || {});
    const res = await fetch(apiBase + "/api/v1/open" + path, {
      method: "POST",
      headers: { "Content-Type": "application/json", ...signOpenRequest(path, body) },
      body,
    });
    const text = await res.text();
    let data;
    try {
      data = text ? JSON.parse(text) : null;
    } catch (e) {
      throw new Error("lumox: invalid json response");
    }
    if (!data || data.code !== 200) {
      const err = new Error((data && data.msg) || "lumox error");
      err.code = data && data.code;
      throw err;
    }
    return data.data;
  }

  return {
    /** 换票：ticket → { identity, balance, refresh_ticket }（identity 5 分钟、refresh_ticket 10 分钟） */
    exchange(ticket) {
      return callOpen("/sso/exchange", { ticket });
    },
    /** 续期：refresh_ticket → 新的一对 { identity, balance, refresh_ticket } */
    refresh(refreshTicket) {
      return callOpen("/sso/refresh", { refresh_ticket: refreshTicket });
    },
    /** 扣积分：identity + credits + ref_id + remark → { balance }（ref_id 幂等） */
    deduct(identity, credits, refId, remark) {
      return callOpen("/deduct", {
        identity,
        credits,
        ref_id: refId,
        remark: remark || "",
      });
    },
    /** 暴露签名函数，便于自定义扩展其它 /open/* 接口 */
    signOpenRequest,
  };
}

/**
 * 初始化：app=应用编码（必填），appSecret=签名密钥（必填，仅服务端持有），apiBase=平台地址（可选）。
 */
function init(opts) {
  if (!opts || !opts.app || !opts.appSecret) {
    throw new Error("[lumox] init: app and appSecret are required");
  }
  return createClient(opts);
}

/**
 * 统一网关客户端（用户侧）：用 Access Token 调用上架应用（自研 + 第三方纯 API）。
 *
 *   const { initApp } = require("lumoxtools");
 *   const app = initApp({ apiKey: "lmx_xxx", apiBase: "https://api.lumoxtools.com" });
 *   const r = await app.call("yt-downloader", "GET", "/get_available_quality/abc123", "x=1");
 *   // { status, contentType, body, cost, balance, requestId }
 */
function createAppClient(opts) {
  const apiKey = opts.apiKey;
  const apiBase = (opts.apiBase || "https://api.lumoxtools.com").replace(/\/+$/, "");

  async function call(code, method, subPath, rawQuery, body, contentType) {
    if (!code) throw new Error("[lumox] call: code is required");
    if (!subPath.startsWith("/")) subPath = "/" + subPath;
    let url = `${apiBase}/api/v1/apps/${code}${subPath}`;
    if (rawQuery) url += "?" + rawQuery;
    const headers = { "x-lumoxtools-apikey": apiKey };
    if (contentType) headers["X-Content-Type"] = contentType;
    const res = await fetch(url, {
      method: (method || "GET").toUpperCase(),
      headers,
      body: body == null ? undefined : Buffer.isBuffer(body) ? body : String(body),
    });
    const text = await res.text();
    return {
      status: res.status,
      contentType: res.headers.get("content-type") || "",
      body: text,
      cost: Number(res.headers.get("x-lumox-cost") || 0),
      balance: Number(res.headers.get("x-lumox-balance") || 0),
      requestId: res.headers.get("x-lumox-request-id") || "",
    };
  }

  return {
    call,
    get(code, subPath, rawQuery) {
      return call(code, "GET", subPath, rawQuery);
    },
    post(code, subPath, rawQuery, body, contentType) {
      return call(code, "POST", subPath, rawQuery, body, contentType);
    },
    put(code, subPath, rawQuery, body, contentType) {
      return call(code, "PUT", subPath, rawQuery, body, contentType);
    },
    patch(code, subPath, rawQuery, body, contentType) {
      return call(code, "PATCH", subPath, rawQuery, body, contentType);
    },
    // DELETE 用 del（"use strict" 下 delete 是保留字，不能作函数名）
    del(code, subPath, rawQuery, body, contentType) {
      return call(code, "DELETE", subPath, rawQuery, body, contentType);
    },
  };
}

/**
 * 初始化网关客户端：apiKey=Access Token（必填），apiBase=平台地址（可选）。
 */
function initApp(opts) {
  if (!opts || !opts.apiKey) {
    throw new Error("[lumox] initApp: apiKey is required");
  }
  return createAppClient(opts);
}

module.exports = { init, initApp };
