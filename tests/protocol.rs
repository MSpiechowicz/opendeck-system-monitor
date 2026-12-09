//! Plays OpenDeck: a local WebSocket server starts the real plugin binary with the
//! usual CLI flags and checks what it sends back for each event of the OpenAction API.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

type Ws = WebSocketStream<tokio::net::TcpStream>;

async fn recv(ws: &mut Ws) -> Value {
	loop {
		let msg = tokio::time::timeout(Duration::from_secs(3), ws.next()).await.expect("plugin went quiet").unwrap().unwrap();
		if let Message::Text(t) = msg {
			return serde_json::from_str(&t).unwrap();
		}
	}
}

/// The next message with this event and context, skipping everything else.
async fn expect(ws: &mut Ws, event: &str, ctx: &str) -> Value {
	loop {
		let m = recv(ws).await;
		if m["event"] == event && m["context"] == ctx {
			return m;
		}
	}
}

async fn send(ws: &mut Ws, v: Value) {
	ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

fn ev(event: &str, metric: &str, ctx: &str, settings: Value) -> Value {
	json!({ "event": event, "action": format!("io.github.mspiechowicz.systemmonitor.{metric}"), "context": ctx, "device": "dev",
		"payload": { "settings": settings, "controller": "Keypad", "state": 0, "isInMultiAction": false } })
}

fn to_plugin(metric: &str, ctx: &str, payload: Value) -> Value {
	json!({ "event": "sendToPlugin", "action": format!("io.github.mspiechowicz.systemmonitor.{metric}"), "context": ctx, "payload": payload })
}

fn svg(img: &Value) -> String {
	let b64 = img["payload"]["image"].as_str().unwrap().strip_prefix("data:image/svg+xml;base64,").unwrap();
	let val = |c: u8| match c {
		b'A'..=b'Z' => c - b'A',
		b'a'..=b'z' => c - b'a' + 26,
		b'0'..=b'9' => c - b'0' + 52,
		b'+' => 62,
		_ => 63,
	} as u32;
	let mut out = Vec::new();
	for chunk in b64.as_bytes().chunks(4) {
		let pad = chunk.iter().filter(|&&c| c == b'=').count();
		let n = chunk.iter().filter(|&&c| c != b'=').fold(0u32, |n, &c| n << 6 | val(c)) << (6 * pad);
		out.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8][..3 - pad]);
	}
	String::from_utf8(out).unwrap()
}

#[tokio::test]
async fn talks_openaction() {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let port = listener.local_addr().unwrap().port().to_string();
	let info = json!({ "application": { "platform": "linux", "version": "test" }, "plugin": { "uuid": "x", "version": "0" }, "devices": [] });
	let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_systemmonitor"))
		.args(["-port", &port, "-pluginUUID", "io.github.mspiechowicz.systemmonitor", "-registerEvent", "registerPlugin", "-info"])
		.arg(info.to_string())
		.kill_on_drop(true)
		.spawn()
		.unwrap();
	let (stream, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept()).await.unwrap().unwrap();
	let mut ws = accept_async(stream).await.unwrap();
	assert_eq!(recv(&mut ws).await["event"], "registerPlugin");

	// Keys appear with an empty title and start animating in their saved style.
	send(&mut ws, ev("willAppear", "cpu", "cpu", json!({}))).await;
	assert_eq!(expect(&mut ws, "setTitle", "cpu").await["payload"]["title"], "");
	assert!(svg(&expect(&mut ws, "setImage", "cpu").await).contains("CPU LOAD"));
	send(&mut ws, ev("willAppear", "ram", "ram", json!({ "style": "liquid" }))).await;
	let ram = svg(&expect(&mut ws, "setImage", "ram").await);
	assert!(ram.contains("% of ") && ram.contains(">GB<"), "{ram}");
	// ~10 fps: a few more frames of the same key within a second.
	for _ in 0..3 {
		expect(&mut ws, "setImage", "cpu").await;
	}

	// The settings panel: it gets the style, and picking one saves it.
	send(&mut ws, json!({ "event": "propertyInspectorDidAppear", "action": "io.github.mspiechowicz.systemmonitor.cpu", "context": "cpu", "device": "dev" })).await;
	assert_eq!(expect(&mut ws, "sendToPropertyInspector", "cpu").await["payload"], json!({ "type": "state", "style": "sparkline" }));
	send(&mut ws, to_plugin("cpu", "cpu", json!({ "type": "setStyle", "style": "liquidhistory" }))).await;
	assert_eq!(expect(&mut ws, "setSettings", "cpu").await["payload"], json!({ "style": "liquidhistory" }));
	assert_eq!(expect(&mut ws, "sendToPropertyInspector", "cpu").await["payload"]["style"], "liquidhistory");
	let frame = svg(&expect(&mut ws, "setImage", "cpu").await);
	assert!(!frame.contains("CPU LOAD") && frame.contains("CPU load"), "{frame}");

	// An unknown style falls back to sparkline; "apply to all" sets every key.
	send(&mut ws, to_plugin("cpu", "cpu", json!({ "type": "applyAll", "style": "nope" }))).await;
	let mut saved = std::collections::BTreeSet::new();
	while saved.len() < 2 {
		let m = recv(&mut ws).await;
		if m["event"] == "setSettings" {
			assert_eq!(m["payload"]["style"], "sparkline");
			saved.insert(m["context"].as_str().unwrap().to_string());
		}
	}

	// A key that goes away gets no more frames.
	send(&mut ws, ev("willDisappear", "ram", "ram", json!({}))).await;
	let drain = tokio::time::Instant::now() + Duration::from_millis(300); // frames already on the way
	while tokio::time::Instant::now() < drain {
		recv(&mut ws).await;
	}
	let until = tokio::time::Instant::now() + Duration::from_millis(600);
	while tokio::time::Instant::now() < until {
		let m = recv(&mut ws).await;
		assert!(!(m["event"] == "setImage" && m["context"] == "ram"), "frame for a removed key");
	}

	drop(ws);
	let status = tokio::time::timeout(Duration::from_secs(3), child.wait()).await.expect("plugin did not exit").unwrap();
	assert!(status.success());
}
