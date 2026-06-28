use axum::{
    extract::State,
    http::header,
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use chrono::Local;
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};
use tokio_tungstenite::tungstenite::Message as WsMessage;

// ═══════════════════════════════════════════════════════
// 内嵌赛牛 SDK 文件（编译时打包进 exe）
// ═══════════════════════════════════════════════════════

const SAINIU_FILES: &[(&str, &[u8])] = &[
    ("sainiu.exe", include_bytes!("../embed/sainiu/sainiu.exe")),
    (
        "SaiNiuApi.dll",
        include_bytes!("../embed/sainiu/SaiNiuApi.dll"),
    ),
    (
        "SaiNiuServer.dll",
        include_bytes!("../embed/sainiu/SaiNiuServer.dll"),
    ),
    (
        "SaiNiuSys.dll",
        include_bytes!("../embed/sainiu/SaiNiuSys.dll"),
    ),
    ("YYDS.fne", include_bytes!("../embed/sainiu/YYDS.fne")),
    ("const.fne", include_bytes!("../embed/sainiu/const.fne")),
    ("dp1.fne", include_bytes!("../embed/sainiu/dp1.fne")),
    ("krnln.fnr", include_bytes!("../embed/sainiu/krnln.fnr")),
    ("mp3.run", include_bytes!("../embed/sainiu/mp3.run")),
    ("spec.fne", include_bytes!("../embed/sainiu/spec.fne")),
];

/// 首次运行时释放赛牛 SDK 到 exe 同目录下的 sainiu/ 文件夹
fn extract_sainiu() -> std::path::PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap());
    let sainiu_dir = exe_dir.join("sainiu");
    let marker = sainiu_dir.join(".extracted");

    if marker.exists() {
        tracing::info!("赛牛 SDK 已释放: {}", sainiu_dir.display());
        return sainiu_dir;
    }

    tracing::info!("首次运行，释放赛牛 SDK...");
    std::fs::create_dir_all(&sainiu_dir).ok();
    for (name, data) in SAINIU_FILES {
        let path = sainiu_dir.join(name);
        if let Err(e) = std::fs::write(&path, data) {
            tracing::error!("释放 {name} 失败: {e}");
        }
    }
    std::fs::write(&marker, "ok").ok();
    tracing::info!("赛牛 SDK 释放完成: {}", sainiu_dir.display());
    sainiu_dir
}

/// 启动赛牛服务
/// Windows: 通过 FFI 加载 SaiNiuApi.dll 启动服务
/// 其他平台: 尝试启动 sainiu.exe（会失败，正常）
fn launch_sainiu(sainiu_dir: &std::path::Path, config: &SaiNiuConfig) {
    #[cfg(target_os = "windows")]
    {
        let dll_path = sainiu_dir.join("SaiNiuApi.dll");
        if !dll_path.exists() {
            tracing::warn!("SaiNiuApi.dll 不存在: {}", dll_path.display());
            return;
        }
        // Windows 上通过 DLL 启动赛牛服务
        unsafe {
            let lib = match libloading::Library::new(&dll_path) {
                Ok(lib) => lib,
                Err(e) => {
                    tracing::error!("加载 SaiNiuApi.dll 失败: {e}");
                    return;
                }
            };
            // StdCall 调用约定 (与 C# DllImport 一致)
            type StartFn = unsafe extern "stdcall" fn(
                i32,
                i32,
                i32,
                i32,
                i32,
                i32,
                *const u8,
                i32,
                i32,
            ) -> *const i8;
            let start: libloading::Symbol<StartFn> = match lib.get(b"Access_ServerStart") {
                Ok(f) => f,
                Err(e) => {
                    tracing::error!("找不到 Access_ServerStart: {e}");
                    return;
                }
            };
            // sign_key 需要以 null 结尾的 C 字符串
            let sign_key_cstr = std::ffi::CString::new(config.sign_key.as_str()).unwrap();
            let result = start(
                config.port as i32,                  // port
                1,                                   // websocket = true
                1,                                   // http = true
                0,                                   // remote = false
                1,                                   // log = true
                0,                                   // ws_max (0=不限)
                sign_key_cstr.as_ptr() as *const u8, // sign_key
                1,                                   // sha256 = true
                0,                                   // version_tip = false
            );
            if !result.is_null() {
                let msg = std::ffi::CStr::from_ptr(result).to_string_lossy();
                tracing::info!("赛牛服务启动: {msg}");
            }
            // 保持 lib 不被 drop（服务需要持续运行）
            std::mem::forget(lib);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let exe_path = sainiu_dir.join("sainiu.exe");
        match std::process::Command::new(&exe_path)
            .current_dir(sainiu_dir)
            .spawn()
        {
            Ok(_) => tracing::info!("赛牛服务已启动"),
            Err(e) => tracing::warn!("赛牛启动失败（非 Windows 正常）: {e}"),
        }
        let _ = config; // suppress unused warning
    }
}

/// 计算赛牛签名
fn sainiu_sign(sign_key: &str, post: &str, timestamp: u64, use_sha256: bool) -> String {
    use std::fmt::Write;
    let data = format!("{post}{timestamp}{sign_key}");
    let bytes = data.as_bytes();
    if use_sha256 {
        // 简易 SHA256（用 ring 或手动实现太重，这里用 hmac 逻辑）
        // 实际上赛牛的 sha256 就是普通 sha256 hash，不是 hmac
        let digest = sha256_simple(bytes);
        digest
    } else {
        // MD5
        let digest = md5_simple(bytes);
        digest
    }
}

fn sha256_simple(data: &[u8]) -> String {
    // 最简 SHA256 实现（用系统命令或内联）
    // 为了不加依赖，用 reqwest 内置的
    use std::fmt::Write;
    let mut hasher = Sha256::new();
    hasher.update(data);
    let result = hasher.finalize();
    let mut s = String::with_capacity(64);
    for b in result {
        let _ = write!(s, "{b:02x}");
    }
    s
}

// 简易 SHA256（内联实现，避免额外依赖）
struct Sha256 {
    state: [u32; 8],
    buf: Vec<u8>,
    total: u64,
}
impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: Vec::new(),
            total: 0,
        }
    }
    fn update(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
        self.total += data.len() as u64;
    }
    fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total * 8;
        self.buf.push(0x80);
        while self.buf.len() % 64 != 56 {
            self.buf.push(0);
        }
        self.buf.extend_from_slice(&bit_len.to_be_bytes());
        for chunk in self.buf.chunks(64) {
            let mut w = [0u32; 64];
            for i in 0..16 {
                w[i] = u32::from_be_bytes([
                    chunk[i * 4],
                    chunk[i * 4 + 1],
                    chunk[i * 4 + 2],
                    chunk[i * 4 + 3],
                ]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
            const K: [u32; 64] = [
                0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
                0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
                0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
                0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
                0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
                0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
                0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
                0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
                0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
                0xc67178f2,
            ];
            for i in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let t1 = h
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let t2 = s0.wrapping_add(maj);
                h = g;
                g = f;
                f = e;
                e = d.wrapping_add(t1);
                d = c;
                c = b;
                b = a;
                a = t1.wrapping_add(t2);
            }
            self.state[0] = self.state[0].wrapping_add(a);
            self.state[1] = self.state[1].wrapping_add(b);
            self.state[2] = self.state[2].wrapping_add(c);
            self.state[3] = self.state[3].wrapping_add(d);
            self.state[4] = self.state[4].wrapping_add(e);
            self.state[5] = self.state[5].wrapping_add(f);
            self.state[6] = self.state[6].wrapping_add(g);
            self.state[7] = self.state[7].wrapping_add(h);
        }
        let mut out = [0u8; 32];
        for (i, s) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&s.to_be_bytes());
        }
        out
    }
}

fn md5_simple(_data: &[u8]) -> String {
    "not_implemented".into()
}

// ═══════════════════════════════════════════════════════
// Config
// ═══════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Config {
    #[serde(default = "default_server")]
    server: ServerConfig,
    #[serde(default)]
    sainiu: SaiNiuConfig,
    #[serde(default)]
    llm: LlmConfig,
    #[serde(default)]
    ai: AiConfig,
    #[serde(default)]
    reply: ReplyConfig,
    #[serde(default)]
    transfer: TransferConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ServerConfig {
    #[serde(default = "default_port")]
    port: u16,
    #[serde(default = "default_password")]
    password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct SaiNiuConfig {
    #[serde(default = "default_sainiu_url")]
    url: String,
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    access_id: String,
    #[serde(default)]
    access_key: String,
    #[serde(default = "default_sign_key")]
    sign_key: String,
    #[serde(default = "default_sainiu_port")]
    port: u16,
}

fn default_sign_key() -> String {
    "111111".into()
}
fn default_sainiu_port() -> u16 {
    3030
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct LlmConfig {
    #[serde(default)]
    base_url: String,
    #[serde(default)]
    api_key: String,
    #[serde(default = "default_model")]
    model: String,
    #[serde(default)]
    vision_model: String,
    #[serde(default)]
    vision_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct AiConfig {
    #[serde(default = "default_prompt")]
    prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ReplyConfig {
    #[serde(default = "default_mode")]
    mode: String,
    #[serde(default = "default_max_length")]
    max_length: usize,
    #[serde(default = "default_timeout")]
    timeout_secs: u64,
    #[serde(default = "default_history")]
    history_turns: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct TransferConfig {
    #[serde(default)]
    enabled: bool,
    #[serde(default = "default_keywords")]
    keywords: Vec<String>,
    #[serde(default = "default_on_uncertain")]
    on_uncertain: String,
}

fn default_server() -> ServerConfig {
    ServerConfig {
        port: 8000,
        password: "admin123".into(),
    }
}
fn default_port() -> u16 {
    8000
}
fn default_password() -> String {
    "admin123".into()
}
fn default_sainiu_url() -> String {
    "ws://127.0.0.1:3030".into()
}
fn default_model() -> String {
    "qwen-plus".into()
}
fn default_prompt() -> String {
    "你是淘宝店铺客服，热情专业，简洁回答客户问题。".into()
}
fn default_mode() -> String {
    "auto".into()
}
fn default_max_length() -> usize {
    200
}
fn default_timeout() -> u64 {
    30
}
fn default_history() -> usize {
    20
}
fn default_keywords() -> Vec<String> {
    vec!["投诉".into(), "退款".into(), "找人工".into(), "转接".into()]
}
fn default_on_uncertain() -> String {
    "transfer".into()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server: default_server(),
            sainiu: SaiNiuConfig {
                url: default_sainiu_url(),
                enabled: false,
                access_id: String::new(),
                access_key: String::new(),
                sign_key: default_sign_key(),
                port: default_sainiu_port(),
            },
            llm: LlmConfig {
                base_url: String::new(),
                api_key: String::new(),
                model: default_model(),
                vision_model: String::new(),
                vision_enabled: false,
            },
            ai: AiConfig {
                prompt: default_prompt(),
            },
            reply: ReplyConfig {
                mode: default_mode(),
                max_length: default_max_length(),
                timeout_secs: default_timeout(),
                history_turns: default_history(),
            },
            transfer: TransferConfig {
                enabled: false,
                keywords: default_keywords(),
                on_uncertain: default_on_uncertain(),
            },
        }
    }
}

fn load_config() -> Config {
    std::fs::read_to_string("config.toml")
        .ok()
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_config(config: &Config) -> Result<(), String> {
    let s = toml::to_string_pretty(config).map_err(|e| e.to_string())?;
    std::fs::write("config.toml", s).map_err(|e| e.to_string())
}

// ═══════════════════════════════════════════════════════
// App State
// ═══════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize)]
struct ChatMessage {
    role: String, // "user" / "assistant"
    content: String,
    timestamp: String,
    buyer: String,
    seller: String,
}

#[derive(Debug, Default, Serialize)]
struct Stats {
    total_messages: u64,
    total_replies: u64,
    today_messages: u64,
    today_replies: u64,
    sainiu_connected: bool,
    llm_configured: bool,
}

struct AppState {
    config: RwLock<Config>,
    sessions: RwLock<HashMap<String, VecDeque<ChatMessage>>>,
    recent: RwLock<VecDeque<ChatMessage>>,
    stats: RwLock<Stats>,
    sainiu_tx: RwLock<Option<mpsc::Sender<String>>>,
}

// ═══════════════════════════════════════════════════════
// LLM Client
// ═══════════════════════════════════════════════════════

async fn call_llm(
    config: &LlmConfig,
    prompt: &str,
    messages: &[ChatMessage],
    user_msg: &str,
) -> Result<String, String> {
    if config.base_url.is_empty() || config.api_key.is_empty() {
        return Err("LLM 未配置".into());
    }

    let mut chat_messages = vec![serde_json::json!({"role": "system", "content": prompt})];
    for m in messages {
        chat_messages.push(serde_json::json!({"role": m.role, "content": m.content}));
    }
    chat_messages.push(serde_json::json!({"role": "user", "content": user_msg}));

    let body = serde_json::json!({
        "model": config.model,
        "messages": chat_messages,
        "temperature": 0.7,
        "max_tokens": 500,
    });

    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{}/chat/completions", config.base_url))
        .header("Authorization", format!("Bearer {}", config.api_key))
        .header("Content-Type", "application/json")
        .json(&body)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("LLM 请求失败: {e}"))?;

    let data: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("LLM 响应解析失败: {e}"))?;

    data["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| format!("LLM 响应格式错误: {data}"))
}

// ═══════════════════════════════════════════════════════
// SaiNiu WebSocket
// ═══════════════════════════════════════════════════════

async fn sainiu_loop(state: Arc<AppState>) {
    loop {
        let config = state.config.read().await.clone();
        if !config.sainiu.enabled || config.sainiu.url.is_empty() {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            continue;
        }

        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let sign = sainiu_sign(&config.sainiu.sign_key, "ws", ts, true);
        let ws_url = format!("{}?time={}&sign={}", config.sainiu.url, ts, sign);
        tracing::info!("连接赛牛: {}", config.sainiu.url);
        match tokio_tungstenite::connect_async(&ws_url).await {
            Ok((ws, _)) => {
                tracing::info!("赛牛 WebSocket 已连接");
                state.stats.write().await.sainiu_connected = true;

                let (mut write, mut read) = ws.split();

                // 发送 Init 初始化
                {
                    let cfg = state.config.read().await;
                    let ts_init = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_millis() as u64;
                    let sign_init = sainiu_sign(&cfg.sainiu.sign_key, "Init", ts_init, true);
                    let init_msg = serde_json::json!({
                        "type": "Invoke_SaiNiu",
                        "traceId": "Access_Init",
                        "codeType": "Access",
                        "post": "Init",
                        "data": {
                            "AccessType": 0,
                            "AccessId": cfg.sainiu.access_id,
                            "AccessKey": cfg.sainiu.access_key,
                            "ForceLogin": true
                        },
                        "time": ts_init,
                        "sign": sign_init
                    });
                    let _ = write.send(WsMessage::Text(init_msg.to_string())).await;
                    tracing::info!("赛牛 Init 已发送");
                }

                // 等 Init 响应后发 SysInit
                if let Some(Ok(WsMessage::Text(resp))) = read.next().await {
                    tracing::info!("赛牛 Init 响应: {}", &resp[..resp.len().min(200)]);
                    let cfg = state.config.read().await;
                    let ts_sys = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_millis() as u64;
                    let sign_sys = sainiu_sign(&cfg.sainiu.sign_key, "SysInit", ts_sys, true);
                    let sys_msg = serde_json::json!({
                        "type": "Invoke_SaiNiu",
                        "traceId": "SysInit",
                        "codeType": "Access",
                        "post": "SysInit",
                        "data": {
                            "number": 20,
                            "port": 2030,
                            "token": true,
                            "connect": true,
                            "disconnect": true,
                            "newMessage": true,
                            "groupMessage": true,
                            "notice": true,
                            "event": true,
                            "assistant": true
                        },
                        "time": ts_sys,
                        "sign": sign_sys
                    });
                    let _ = write.send(WsMessage::Text(sys_msg.to_string())).await;
                    tracing::info!("赛牛 SysInit 已发送");
                }
                let (tx, mut rx) = mpsc::channel::<String>(100);
                *state.sainiu_tx.write().await = Some(tx);

                // 发送任务
                let send_task = tokio::spawn(async move {
                    while let Some(msg) = rx.recv().await {
                        if write.send(WsMessage::Text(msg)).await.is_err() {
                            break;
                        }
                    }
                });

                // 接收消息
                while let Some(Ok(msg)) = read.next().await {
                    if let WsMessage::Text(text) = msg {
                        handle_sainiu_message(&state, &text).await;
                    }
                }

                send_task.abort();
                state.stats.write().await.sainiu_connected = false;
                *state.sainiu_tx.write().await = None;
                tracing::warn!("赛牛断开");
            }
            Err(e) => {
                tracing::error!("赛牛连接失败: {e}");
                state.stats.write().await.sainiu_connected = false;
            }
        }

        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

async fn handle_sainiu_message(state: &AppState, raw: &str) {
    let Ok(msg) = serde_json::from_str::<serde_json::Value>(raw) else {
        return;
    };

    // 解析赛牛推送消息
    let msg_type = msg["data"]["msgType"].as_str().unwrap_or("");
    if msg_type != "文本消息" {
        return;
    } // 暂只处理文本

    let buyer = msg["data"]["buyerNick"].as_str().unwrap_or("").to_string();
    let seller = msg["data"]["loginNick"].as_str().unwrap_or("").to_string();
    let text = msg["data"]["message"].as_str().unwrap_or("").to_string();
    if buyer.is_empty() || text.is_empty() {
        return;
    }

    tracing::info!("收到消息: {buyer} → {text}");

    // 统计
    {
        let mut stats = state.stats.write().await;
        stats.total_messages += 1;
        stats.today_messages += 1;
    }

    // 检查转人工关键词
    let config = state.config.read().await.clone();
    if config.transfer.enabled {
        for kw in &config.transfer.keywords {
            if text.contains(kw.as_str()) {
                tracing::info!("触发转人工关键词: {kw}");
                // TODO: 调赛牛转人工 API
                return;
            }
        }
    }

    // 取历史
    let session_key = format!("{seller}:{buyer}");
    let history: Vec<ChatMessage> = {
        let sessions = state.sessions.read().await;
        sessions
            .get(&session_key)
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    };

    // 调 LLM
    let reply = match call_llm(&config.llm, &config.ai.prompt, &history, &text).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("LLM 错误: {e}");
            return;
        }
    };

    // 截断
    let reply = if reply.chars().count() > config.reply.max_length {
        reply.chars().take(config.reply.max_length).collect()
    } else {
        reply
    };

    let now = Local::now().format("%H:%M").to_string();

    // 存历史
    {
        let mut sessions = state.sessions.write().await;
        let q = sessions.entry(session_key).or_insert_with(VecDeque::new);
        q.push_back(ChatMessage {
            role: "user".into(),
            content: text.clone(),
            timestamp: now.clone(),
            buyer: buyer.clone(),
            seller: seller.clone(),
        });
        q.push_back(ChatMessage {
            role: "assistant".into(),
            content: reply.clone(),
            timestamp: now.clone(),
            buyer: buyer.clone(),
            seller: seller.clone(),
        });
        while q.len() > config.reply.history_turns * 2 {
            q.pop_front();
        }
    }

    // 存最近对话（数据页展示）
    {
        let mut recent = state.recent.write().await;
        recent.push_back(ChatMessage {
            role: "user".into(),
            content: text,
            timestamp: now.clone(),
            buyer: buyer.clone(),
            seller: seller.clone(),
        });
        recent.push_back(ChatMessage {
            role: "assistant".into(),
            content: reply.clone(),
            timestamp: now,
            buyer: buyer.clone(),
            seller: seller.clone(),
        });
        while recent.len() > 100 {
            recent.pop_front();
        }
    }

    // 发送回复（auto 模式）
    if config.reply.mode == "auto" {
        send_sainiu_reply(state, &seller, &buyer, &reply).await;
    }

    // 统计
    state.stats.write().await.total_replies += 1;
    state.stats.write().await.today_replies += 1;
}

async fn send_sainiu_reply(state: &AppState, seller: &str, buyer: &str, text: &str) {
    let tx = state.sainiu_tx.read().await;
    if let Some(tx) = tx.as_ref() {
        let msg = serde_json::json!({
            "type": "Function",
            "codeType": "SendMessages",
            "data": {
                "userNick": seller,
                "buyerNick": buyer,
                "content": text,
                "contentType": "text",
            }
        });
        let _ = tx.send(msg.to_string()).await;
        tracing::info!("回复 {buyer}: {text}");
    }
}

// ═══════════════════════════════════════════════════════
// Web Pages (内嵌 HTML)
// ═══════════════════════════════════════════════════════

async fn home_page() -> Html<&'static str> {
    Html(include_str!("pages/home.html"))
}

async fn app_page() -> Html<&'static str> {
    Html(include_str!("pages/app.html"))
}

async fn customer_ops_command_css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../crates/cs-api/static/customer_ops_command.css"),
    )
}

async fn customer_ops_command_js() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        include_str!("../crates/cs-api/static/customer_ops_command.js"),
    )
}

// ═══════════════════════════════════════════════════════
// API Routes
// ═══════════════════════════════════════════════════════

async fn api_get_config(State(state): State<Arc<AppState>>) -> Json<Config> {
    Json(state.config.read().await.clone())
}

async fn api_save_config(
    State(state): State<Arc<AppState>>,
    Json(new_config): Json<Config>,
) -> Json<serde_json::Value> {
    if let Err(e) = save_config(&new_config) {
        return Json(serde_json::json!({"ok": false, "error": e}));
    }
    let mut config = state.config.write().await;
    config.llm = new_config.llm;
    config.ai = new_config.ai;
    config.reply = new_config.reply;
    config.transfer = new_config.transfer;
    config.sainiu = new_config.sainiu;
    config.server = new_config.server;
    Json(serde_json::json!({"ok": true}))
}

async fn api_stats(State(state): State<Arc<AppState>>) -> Json<Stats> {
    let mut stats = state.stats.write().await;
    stats.llm_configured = {
        let c = state.config.read().await;
        !c.llm.base_url.is_empty() && !c.llm.api_key.is_empty()
    };
    Json(Stats {
        total_messages: stats.total_messages,
        total_replies: stats.total_replies,
        today_messages: stats.today_messages,
        today_replies: stats.today_replies,
        sainiu_connected: stats.sainiu_connected,
        llm_configured: stats.llm_configured,
    })
}

async fn api_recent(State(state): State<Arc<AppState>>) -> Json<Vec<ChatMessage>> {
    let recent = state.recent.read().await;
    Json(recent.iter().rev().take(50).cloned().collect())
}

async fn api_start_sainiu(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let config = state.config.read().await.clone();
    if config.sainiu.access_id.is_empty() || config.sainiu.access_key.is_empty() {
        return Json(serde_json::json!({"ok": false, "error": "请先填写 Access ID 和 Access Key"}));
    }
    let sainiu_dir = extract_sainiu();
    launch_sainiu(&sainiu_dir, &config.sainiu);
    Json(serde_json::json!({"ok": true, "message": "赛牛服务已启动，正在连接..."}))
}

async fn api_test_chat(
    State(state): State<Arc<AppState>>,
    Json(req): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let text = req["message"].as_str().unwrap_or("");
    if text.is_empty() {
        return Json(serde_json::json!({"error": "消息不能为空"}));
    }
    let config = state.config.read().await.clone();
    match call_llm(&config.llm, &config.ai.prompt, &[], text).await {
        Ok(reply) => Json(serde_json::json!({"reply": reply})),
        Err(e) => Json(serde_json::json!({"error": e})),
    }
}

// ═══════════════════════════════════════════════════════
// Main
// ═══════════════════════════════════════════════════════

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter("ai_cs=info")
        .init();

    let config = load_config();

    // 释放并启动赛牛
    let sainiu_dir = extract_sainiu();
    if config.sainiu.enabled {
        launch_sainiu(&sainiu_dir, &config.sainiu);
    }
    let port = config.server.port;

    let state = Arc::new(AppState {
        config: RwLock::new(config),
        sessions: RwLock::new(HashMap::new()),
        recent: RwLock::new(VecDeque::new()),
        stats: RwLock::new(Stats::default()),
        sainiu_tx: RwLock::new(None),
    });

    // 启动赛牛 WebSocket 连接
    let sainiu_state = state.clone();
    tokio::spawn(async move { sainiu_loop(sainiu_state).await });

    // Web 路由
    let app = Router::new()
        .route("/", get(home_page))
        .route("/app", get(app_page))
        .route(
            "/assets/customer_ops_command.css",
            get(customer_ops_command_css),
        )
        .route(
            "/assets/customer_ops_command.js",
            get(customer_ops_command_js),
        )
        .route("/api/config", get(api_get_config).post(api_save_config))
        .route("/api/stats", get(api_stats))
        .route("/api/recent", get(api_recent))
        .route("/api/test", post(api_test_chat))
        .route("/api/sainiu/start", post(api_start_sainiu))
        .layer(tower_http::cors::CorsLayer::permissive())
        .with_state(state);

    tracing::info!("AI 客服启动: http://127.0.0.1:{port}");
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}"))
        .await
        .unwrap();

    // 自动打开浏览器
    let url = format!("http://127.0.0.1:{port}");
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("cmd")
                .args(["/c", "start", &url])
                .spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(&url).spawn();
        }
        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
        }
    });

    println!("╔════════════════════════════════════╗");
    println!("║       AI 客服已启动                 ║");
    println!("║  浏览器打开: http://127.0.0.1:{:<5} ║", port);
    println!("║  关闭此窗口 = 退出程序              ║");
    println!("╚════════════════════════════════════╝");

    axum::serve(listener, app).await.unwrap();
}
