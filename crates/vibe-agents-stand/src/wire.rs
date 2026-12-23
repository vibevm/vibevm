#![deny(unsafe_code)]
use super::*;
fn event(out: &mut Vec<String>, kind: &str, mut v: V) {
    v["type"] = json!(kind);
    if kind.starts_with("response.") {
        v["sequence_number"] = json!(out.len())
    }
    out.push(format!("event: {kind}\ndata: {v}\n\n"))
}
fn chunks(r: &Reply) -> Vec<&str> {
    let width = if r.rate > 0. {
        (r.rate / 10.).ceil() as usize
    } else {
        1024
    };
    let mut start = 0;
    let mut parts = vec![];
    for (i, _) in r.text.char_indices().skip(width).step_by(width) {
        parts.push(&r.text[start..i]);
        start = i
    }
    parts.push(&r.text[start..]);
    parts
}
fn args(v: &V, bad: bool) -> String {
    if bad { "{broken".into() } else { v.to_string() }
}
pub fn encode(path: &str, model: &V, r: &Reply, stream: bool) -> Vec<String> {
    if r.malformed {
        return vec!["event: broken\ndata: {\n\n".into()];
    }
    let mut out = vec![];
    let id = &r.id;
    let call = format!("call_{id}");
    let usage = json!({"input_tokens":8,"output_tokens":4});
    let full = match path {
        "/v1/messages" => {
            let mut msg = json!({"id":format!("msg_{id}"),"type":"message","role":"assistant","model":model,"content":[],"stop_reason":null,"stop_sequence":null,"usage":usage});
            event(&mut out, "message_start", json!({"message":msg}));
            let mut blocks = vec![];
            if !r.thinking.is_empty() {
                blocks.push(json!({"type":"thinking","thinking":r.thinking,"signature":"stand"}))
            }
            if !r.text.is_empty() || r.tool.is_none() {
                blocks.push(json!({"type":"text","text":r.text}))
            }
            if let Some((name, a, bad)) = &r.tool {
                blocks.push(json!({"type":"tool_use","id":call,"name":name,"input":if *bad{json!("{broken")}else{a.clone()}}))
            }
            for (index, b) in blocks.iter().enumerate() {
                let mut empty = b.clone();
                let deltas = match b["type"].as_str().unwrap() {
                    "thinking" => {
                        empty = json!({"type":"thinking","thinking":""});
                        vec![
                            json!({"type":"thinking_delta","thinking":r.thinking}),
                            json!({"type":"signature_delta","signature":"stand"}),
                        ]
                    }
                    "text" => {
                        empty["text"] = json!("");
                        chunks(r)
                            .into_iter()
                            .map(|text| json!({"type":"text_delta","text":text}))
                            .collect()
                    }
                    _ => {
                        empty["input"] = json!({});
                        vec![
                            json!({"type":"input_json_delta","partial_json":args(&b["input"],b["input"].is_string())}),
                        ]
                    }
                };
                event(
                    &mut out,
                    "content_block_start",
                    json!({"index":index,"content_block":empty}),
                );
                for d in deltas {
                    event(
                        &mut out,
                        "content_block_delta",
                        json!({"index":index,"delta":d}),
                    )
                }
                event(&mut out, "content_block_stop", json!({"index":index}));
            }
            msg["content"] = json!(blocks);
            msg["stop_reason"] = json!(r.stop);
            event(
                &mut out,
                "message_delta",
                json!({"delta":{"stop_reason":r.stop,"stop_sequence":null},"usage":usage}),
            );
            event(&mut out, "message_stop", json!({}));
            msg
        }
        "/v1/chat/completions" => {
            let mut base = json!({"id":format!("chatcmpl-{id}"),"object":"chat.completion.chunk","created":1,"model":model});
            let mut msg = json!({"role":"assistant","content":r.text});
            let mut delta = |d: V, f: V| {
                let mut b = base.clone();
                b["choices"] = json!([{"index":0,"delta":d,"finish_reason":f}]);
                out.push(format!("data: {b}\n\n"))
            };
            delta(json!({"role":"assistant"}), V::Null);
            if !r.thinking.is_empty() {
                msg["reasoning_content"] = json!(r.thinking);
                delta(json!({"reasoning_content":r.thinking}), V::Null)
            }
            for text in chunks(r) {
                delta(json!({"content":text}), V::Null)
            }
            if let Some((name, a, bad)) = &r.tool {
                let mut c = json!({"type":"function","id":call,"function":{"name":name,"arguments":args(a,*bad)}});
                msg["tool_calls"] = json!([c]);
                c["index"] = json!(0);
                delta(json!({"tool_calls":[c]}), V::Null)
            }
            let finish = match r.stop.as_str() {
                "tool_use" => "tool_calls",
                "max_tokens" => "length",
                "refusal" => "content_filter",
                _ => "stop",
            };
            delta(json!({}), json!(finish));
            out.push("data: [DONE]\n\n".into());
            base["object"] = json!("chat.completion");
            base["choices"] = json!([{"index":0,"message":msg,"finish_reason":finish}]);
            base["usage"] = json!({"prompt_tokens":8,"completion_tokens":4,"total_tokens":12});
            base
        }
        _ => {
            let mut resp = json!({"id":format!("resp_{id}"),"object":"response","created_at":1,"model":model,"status":"in_progress","output":[],"error":null,"incomplete_details":null});
            event(&mut out, "response.created", json!({"response":resp}));
            let mut items = vec![];
            if !r.thinking.is_empty() {
                let item = json!({"id":format!("rs_{id}"),"type":"reasoning","summary":[{"type":"summary_text","text":r.thinking}]});
                for kind in ["response.output_item.added", "response.output_item.done"] {
                    event(&mut out, kind, json!({"output_index":0,"item":item}))
                }
                items.push(item)
            }
            if !r.text.is_empty() || r.tool.is_none() {
                let i = items.len();
                let mid = format!("msg_{id}");
                let mut item = json!({"id":mid,"type":"message","status":"in_progress","role":"assistant","content":[]});
                event(
                    &mut out,
                    "response.output_item.added",
                    json!({"output_index":i,"item":item}),
                );
                let refusal = r.stop == "refusal";
                let (kind, key) = if refusal {
                    ("refusal", "refusal")
                } else {
                    ("output_text", "text")
                };
                let mut part = json!({"type":kind,(key):"","annotations":[]});
                let fields = json!({"item_id":mid,"output_index":i,"content_index":0});
                let mut payload = fields.clone();
                payload["part"] = part.clone();
                event(&mut out, "response.content_part.added", payload.clone());
                for text in chunks(r) {
                    let mut d = fields.clone();
                    d["delta"] = json!(text);
                    event(&mut out, &format!("response.{kind}.delta"), d)
                }
                let mut done = fields;
                done[key] = json!(r.text);
                event(&mut out, &format!("response.{kind}.done"), done);
                part[key] = json!(r.text);
                payload["part"] = part.clone();
                event(&mut out, "response.content_part.done", payload);
                item["content"] = json!([part]);
                item["status"] = json!("completed");
                event(
                    &mut out,
                    "response.output_item.done",
                    json!({"output_index":i,"item":item}),
                );
                items.push(item)
            }
            if let Some((name, a, bad)) = &r.tool {
                let i = items.len();
                let fid = format!("fc_{id}");
                let mut item = json!({"type":"function_call","name":name,"call_id":call,"id":fid,"status":"in_progress","arguments":""});
                event(
                    &mut out,
                    "response.output_item.added",
                    json!({"output_index":i,"item":item}),
                );
                let arg = args(a, *bad);
                event(
                    &mut out,
                    "response.function_call_arguments.delta",
                    json!({"item_id":fid,"output_index":i,"delta":arg}),
                );
                event(
                    &mut out,
                    "response.function_call_arguments.done",
                    json!({"item_id":fid,"output_index":i,"arguments":arg,"name":name}),
                );
                item["arguments"] = json!(arg);
                item["status"] = json!("completed");
                event(
                    &mut out,
                    "response.output_item.done",
                    json!({"output_index":i,"item":item}),
                );
                items.push(item)
            }
            resp["output"] = json!(items);
            resp["usage"] = json!({"input_tokens":8,"output_tokens":4,"total_tokens":12});
            let status = if r.stop == "max_tokens" {
                resp["incomplete_details"] = json!({"reason":"max_output_tokens"});
                "incomplete"
            } else {
                "completed"
            };
            resp["status"] = json!(status);
            event(
                &mut out,
                &format!("response.{status}"),
                json!({"response":resp}),
            );
            resp
        }
    };
    if stream { out } else { vec![full.to_string()] }
}
