//! 零依赖 Protobuf 线协议读写器，专门解码抖音直播 Webcast 推送帧。

use std::io::Read;

use flate2::read::GzDecoder;

#[derive(Debug, Clone, Default)]
pub struct PushFrame {
    pub seq_id: u64,
    pub log_id: u64,
    pub service: u64,
    pub method: u64,
    pub headers: Vec<(String, String)>,
    pub payload_encoding: String,
    pub payload_type: String,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct PushResponse {
    pub messages: Vec<PushMessage>,
    pub cursor: String,
    pub fetch_interval: u64,
    pub now: u64,
    pub internal_ext: String,
    pub need_ack: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PushMessage {
    pub method: String,
    pub payload: Vec<u8>,
    pub msg_id: u64,
}

#[derive(Debug, Clone, Default)]
pub struct LiveUser {
    pub id: String,
    pub nickname: String,
    pub display_id: String,
}

#[derive(Debug, Clone)]
pub enum DecodedLiveMessage {
    Chat {
        user: LiveUser,
        content: String,
    },
    Gift {
        user: LiveUser,
        gift_id: u64,
        gift_name: String,
        diamond_count: i64,
        combo_count: i64,
        group_id: u64,
        repeat_end: bool,
        combo: bool,
    },
    Fansclub {
        user: LiveUser,
        action_type: u64,
        content: String,
    },
    Member {
        user: LiveUser,
        member_count: i64,
    },
    Like {
        user: LiveUser,
        count: i64,
        total: i64,
    },
    RoomUserSeq {
        total_viewers: i64,
    },
    Social {
        user: LiveUser,
        action: u64,
    },
    Control {
        status: u64,
    },
}

struct WireReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> WireReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.buf.len()
    }

    fn read_varint(&mut self) -> Option<u64> {
        let mut result = 0u64;
        let mut shift = 0u32;
        while self.pos < self.buf.len() && shift < 64 {
            let byte = self.buf[self.pos];
            self.pos += 1;
            result |= u64::from(byte & 0x7f) << shift;
            if (byte & 0x80) == 0 {
                return Some(result);
            }
            shift += 7;
        }
        None
    }

    fn read_tag(&mut self) -> Option<(u32, u8)> {
        let tag = self.read_varint()?;
        let field = (tag >> 3) as u32;
        let wire = (tag & 0x07) as u8;
        Some((field, wire))
    }

    fn read_bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.read_varint()? as usize;
        if self.pos.checked_add(len)? > self.buf.len() {
            return None;
        }
        let slice = &self.buf[self.pos..self.pos + len];
        self.pos += len;
        Some(slice)
    }

    fn read_string(&mut self) -> Option<String> {
        let bytes = self.read_bytes()?;
        Some(String::from_utf8_lossy(bytes).into_owned())
    }

    fn skip(&mut self, wire: u8) -> Option<()> {
        match wire {
            0 => {
                self.read_varint()?;
                Some(())
            }
            1 => {
                if self.pos.checked_add(8)? > self.buf.len() {
                    return None;
                }
                self.pos += 8;
                Some(())
            }
            2 => {
                self.read_bytes()?;
                Some(())
            }
            5 => {
                if self.pos.checked_add(4)? > self.buf.len() {
                    return None;
                }
                self.pos += 4;
                Some(())
            }
            _ => None,
        }
    }
}

struct WireWriter {
    buf: Vec<u8>,
}

impl WireWriter {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn write_varint(&mut self, mut value: u64) {
        loop {
            let mut byte = (value & 0x7f) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            self.buf.push(byte);
            if value == 0 {
                break;
            }
        }
    }

    fn write_tag(&mut self, field: u32, wire: u8) {
        self.write_varint((u64::from(field) << 3) | u64::from(wire));
    }

    fn write_u64(&mut self, field: u32, value: u64) {
        self.write_tag(field, 0);
        self.write_varint(value);
    }

    fn write_bytes(&mut self, field: u32, data: &[u8]) {
        self.write_tag(field, 2);
        self.write_varint(data.len() as u64);
        self.buf.extend_from_slice(data);
    }

    fn write_string(&mut self, field: u32, s: &str) {
        self.write_bytes(field, s.as_bytes());
    }

    fn into_vec(self) -> Vec<u8> {
        self.buf
    }
}

pub fn encode_heartbeat_frame() -> Vec<u8> {
    let mut w = WireWriter::new();
    w.write_string(7, "hb");
    w.into_vec()
}

pub fn encode_ack_frame(log_id: u64, internal_ext: &str) -> Vec<u8> {
    let mut w = WireWriter::new();
    w.write_u64(2, log_id);
    w.write_string(7, "ack");
    w.write_bytes(8, internal_ext.as_bytes());
    w.into_vec()
}

fn decode_header_pair(data: &[u8]) -> Option<(String, String)> {
    let mut r = WireReader::new(data);
    let mut k = String::new();
    let mut v = String::new();
    while !r.is_eof() {
        let (field, wire) = r.read_tag()?;
        match (field, wire) {
            (1, 2) => k = r.read_string()?,
            (2, 2) => v = r.read_string()?,
            _ => r.skip(wire)?,
        }
    }
    Some((k, v))
}

pub fn decode_push_frame(data: &[u8]) -> Option<PushFrame> {
    let mut r = WireReader::new(data);
    let mut frame = PushFrame::default();
    while !r.is_eof() {
        let (field, wire) = r.read_tag()?;
        match (field, wire) {
            (1, 0) => frame.seq_id = r.read_varint()?,
            (2, 0) => frame.log_id = r.read_varint()?,
            (3, 0) => frame.service = r.read_varint()?,
            (4, 0) => frame.method = r.read_varint()?,
            (5, 2) => {
                if let Some(pair) = decode_header_pair(r.read_bytes()?) {
                    frame.headers.push(pair);
                }
            }
            (6, 2) => frame.payload_encoding = r.read_string()?,
            (7, 2) => frame.payload_type = r.read_string()?,
            (8, 2) => frame.payload = r.read_bytes()?.to_vec(),
            _ => r.skip(wire)?,
        }
    }
    Some(frame)
}

pub fn decompress_frame_payload(frame: &PushFrame) -> Vec<u8> {
    let is_gzip = frame.payload_encoding.eq_ignore_ascii_case("gzip")
        || frame
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("compress_type") && v.eq_ignore_ascii_case("gzip"))
        || (frame.payload.len() >= 2 && frame.payload[0] == 0x1f && frame.payload[1] == 0x8b);

    if !is_gzip {
        return frame.payload.clone();
    }
    let mut decoder = GzDecoder::new(frame.payload.as_slice());
    let mut out = Vec::new();
    if decoder.read_to_end(&mut out).is_ok() {
        out
    } else {
        frame.payload.clone()
    }
}

fn decode_push_message(data: &[u8]) -> Option<PushMessage> {
    let mut r = WireReader::new(data);
    let mut msg = PushMessage::default();
    while !r.is_eof() {
        let (field, wire) = r.read_tag()?;
        match (field, wire) {
            (1, 2) => msg.method = r.read_string()?,
            (2, 2) => msg.payload = r.read_bytes()?.to_vec(),
            (3, 0) => msg.msg_id = r.read_varint()?,
            _ => r.skip(wire)?,
        }
    }
    Some(msg)
}

pub fn decode_response(data: &[u8]) -> Option<PushResponse> {
    let mut r = WireReader::new(data);
    let mut resp = PushResponse::default();
    while !r.is_eof() {
        let (field, wire) = r.read_tag()?;
        match (field, wire) {
            (1, 2) => {
                if let Some(m) = decode_push_message(r.read_bytes()?) {
                    resp.messages.push(m);
                }
            }
            (2, 2) => resp.cursor = r.read_string()?,
            (3, 0) => resp.fetch_interval = r.read_varint()?,
            (4, 0) => resp.now = r.read_varint()?,
            (5, 2) => resp.internal_ext = r.read_string()?,
            (9, 0) => resp.need_ack = r.read_varint()? != 0,
            _ => r.skip(wire)?,
        }
    }
    Some(resp)
}

fn decode_user(data: &[u8]) -> LiveUser {
    let mut r = WireReader::new(data);
    let mut user = LiveUser::default();
    while !r.is_eof() {
        let Some((field, wire)) = r.read_tag() else {
            break;
        };
        match (field, wire) {
            (1, 0) => {
                if let Some(id) = r.read_varint() {
                    user.id = id.to_string();
                }
            }
            (3, 2) => {
                if let Some(name) = r.read_string() {
                    user.nickname = name;
                }
            }
            (46, 2) => {
                if let Some(did) = r.read_string() {
                    user.display_id = did;
                }
            }
            _ => {
                if r.skip(wire).is_none() {
                    break;
                }
            }
        }
    }
    user
}

fn decode_gift_struct(data: &[u8]) -> (String, i64, bool) {
    let mut r = WireReader::new(data);
    let mut name = String::new();
    let mut describe = String::new();
    let mut diamond_count = 0i64;
    let mut combo = false;
    while !r.is_eof() {
        let Some((field, wire)) = r.read_tag() else {
            break;
        };
        match (field, wire) {
            (2, 2) => {
                if let Some(s) = r.read_string() {
                    describe = s;
                }
            }
            (10, 0) => {
                if let Some(v) = r.read_varint() {
                    combo = v != 0;
                }
            }
            (12, 0) => {
                if let Some(v) = r.read_varint() {
                    diamond_count = v as i64;
                }
            }
            (16, 2) => {
                if let Some(s) = r.read_string() {
                    name = s;
                }
            }
            _ => {
                if r.skip(wire).is_none() {
                    break;
                }
            }
        }
    }
    let final_name = if !name.is_empty() { name } else { describe };
    (final_name, diamond_count, combo)
}

pub fn decode_live_message(msg: &PushMessage) -> Option<DecodedLiveMessage> {
    let mut r = WireReader::new(&msg.payload);
    match msg.method.as_str() {
        "WebcastChatMessage" => {
            let mut user = LiveUser::default();
            let mut content = String::new();
            while !r.is_eof() {
                let (field, wire) = r.read_tag()?;
                match (field, wire) {
                    (2, 2) => user = decode_user(r.read_bytes()?),
                    (3, 2) => content = r.read_string()?,
                    _ => r.skip(wire)?,
                }
            }
            if content.is_empty() {
                return None;
            }
            Some(DecodedLiveMessage::Chat { user, content })
        }
        "WebcastGiftMessage" => {
            let mut user = LiveUser::default();
            let mut gift_id = 0u64;
            let mut combo_count = 1i64;
            let mut repeat_count = 0i64;
            let mut group_id = 0u64;
            let mut repeat_end = false;
            let mut gift_name = String::new();
            let mut diamond_count = 0i64;
            let mut combo = false;
            while !r.is_eof() {
                let Some((field, wire)) = r.read_tag() else {
                    break;
                };
                match (field, wire) {
                    (2, 0) => {
                        if let Some(v) = r.read_varint() {
                            gift_id = v;
                        }
                    }
                    (5, 0) => {
                        if let Some(v) = r.read_varint() {
                            repeat_count = v as i64;
                        }
                    }
                    (6, 0) => {
                        if let Some(v) = r.read_varint() {
                            combo_count = (v as i64).max(1);
                        }
                    }
                    (7, 2) => {
                        if let Some(b) = r.read_bytes() {
                            user = decode_user(b);
                        }
                    }
                    (9, 0) => {
                        if let Some(v) = r.read_varint() {
                            repeat_end = v != 0;
                        }
                    }
                    (10, 0) => {
                        if let Some(v) = r.read_varint() {
                            repeat_count = repeat_count.max(v as i64);
                        }
                    }
                    (11, 0) | (22, 0) => {
                        if let Some(v) = r.read_varint() {
                            if v != 0 {
                                group_id = v;
                            }
                        }
                    }
                    (15, 2) => {
                        if let Some(b) = r.read_bytes() {
                            let (n, d, c) = decode_gift_struct(b);
                            gift_name = n;
                            diamond_count = d;
                            combo = c;
                        }
                    }
                    _ => {
                        if r.skip(wire).is_none() {
                            break;
                        }
                    }
                }
            }
            let effective_combo = combo_count.max(repeat_count).max(1);
            if gift_name.is_empty() {
                gift_name = format!("礼物#{gift_id}");
            }
            Some(DecodedLiveMessage::Gift {
                user,
                gift_id,
                gift_name,
                diamond_count,
                combo_count: effective_combo,
                group_id,
                repeat_end,
                combo,
            })
        }
        "WebcastFansclubMessage" | "WebcastEcomFansClubMessage" => {
            let mut user = LiveUser::default();
            let mut action_type = 0u64;
            let mut content = String::new();
            while !r.is_eof() {
                let Some((field, wire)) = r.read_tag() else {
                    break;
                };
                match (field, wire) {
                    (2, 0) => {
                        if let Some(v) = r.read_varint() {
                            action_type = v;
                        }
                    }
                    (3, 2) => {
                        if let Some(s) = r.read_string() {
                            content = s;
                        }
                    }
                    (4, 2) => {
                        if let Some(b) = r.read_bytes() {
                            user = decode_user(b);
                        }
                    }
                    _ => {
                        if r.skip(wire).is_none() {
                            break;
                        }
                    }
                }
            }
            if content.is_empty() && user.nickname.is_empty() {
                return None;
            }
            Some(DecodedLiveMessage::Fansclub {
                user,
                action_type,
                content,
            })
        }
        "WebcastMemberMessage" => {
            let mut user = LiveUser::default();
            let mut member_count = 0i64;
            while !r.is_eof() {
                let (field, wire) = r.read_tag()?;
                match (field, wire) {
                    (2, 2) => user = decode_user(r.read_bytes()?),
                    (3, 0) => member_count = r.read_varint()? as i64,
                    _ => r.skip(wire)?,
                }
            }
            Some(DecodedLiveMessage::Member { user, member_count })
        }
        "WebcastLikeMessage" => {
            let mut user = LiveUser::default();
            let mut count = 1i64;
            let mut total = 0i64;
            while !r.is_eof() {
                let (field, wire) = r.read_tag()?;
                match (field, wire) {
                    (2, 0) => count = r.read_varint()? as i64,
                    (3, 0) => total = r.read_varint()? as i64,
                    (5, 2) => user = decode_user(r.read_bytes()?),
                    _ => r.skip(wire)?,
                }
            }
            Some(DecodedLiveMessage::Like { user, count, total })
        }
        "WebcastRoomUserSeqMessage" => {
            let mut total_viewers = 0i64;
            while !r.is_eof() {
                let (field, wire) = r.read_tag()?;
                match (field, wire) {
                    (3, 0) => total_viewers = r.read_varint()? as i64,
                    _ => r.skip(wire)?,
                }
            }
            Some(DecodedLiveMessage::RoomUserSeq { total_viewers })
        }
        "WebcastSocialMessage" => {
            let mut user = LiveUser::default();
            let mut action = 0u64;
            while !r.is_eof() {
                let (field, wire) = r.read_tag()?;
                match (field, wire) {
                    (2, 2) => user = decode_user(r.read_bytes()?),
                    (4, 0) => action = r.read_varint()?,
                    _ => r.skip(wire)?,
                }
            }
            Some(DecodedLiveMessage::Social { user, action })
        }
        "WebcastControlMessage" => {
            let mut status = 0u64;
            while !r.is_eof() {
                let (field, wire) = r.read_tag()?;
                match (field, wire) {
                    (2, 0) => status = r.read_varint()?,
                    _ => r.skip(wire)?,
                }
            }
            Some(DecodedLiveMessage::Control { status })
        }
        other => {
            if cfg!(debug_assertions)
                && (other.contains("Gift")
                    || other.contains("Fans")
                    || other.contains("Club")
                    || other.contains("Light")
                    || other.contains("Badge"))
            {
                eprintln!("[dm-live] unhandled webcast method: {other}");
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::write::GzEncoder;
    use flate2::Compression;

    use super::*;

    #[test]
    fn roundtrip_ack_and_heartbeat_frames() {
        let hb = encode_heartbeat_frame();
        let frame = decode_push_frame(&hb).unwrap();
        assert_eq!(frame.payload_type, "hb");

        let ack = encode_ack_frame(42, "ext_token");
        let frame = decode_push_frame(&ack).unwrap();
        assert_eq!(frame.log_id, 42);
        assert_eq!(frame.payload_type, "ack");
        assert_eq!(frame.payload, b"ext_token");
    }

    #[test]
    fn decodes_gzipped_chat_and_gift_messages() {
        let mut user_w = WireWriter::new();
        user_w.write_u64(1, 10086);
        user_w.write_string(3, "测试观众");
        let user_bytes = user_w.into_vec();

        let mut chat_w = WireWriter::new();
        chat_w.write_bytes(2, &user_bytes);
        chat_w.write_string(3, "医生你好，怎么挂号");
        let chat_bytes = chat_w.into_vec();

        let mut gift_struct_w = WireWriter::new();
        gift_struct_w.write_u64(12, 199);
        gift_struct_w.write_string(16, "比心");
        let gift_struct_bytes = gift_struct_w.into_vec();

        let mut gift_w = WireWriter::new();
        gift_w.write_u64(2, 777);
        gift_w.write_u64(5, 3);
        gift_w.write_bytes(7, &user_bytes);
        gift_w.write_u64(9, 1);
        gift_w.write_bytes(15, &gift_struct_bytes);
        gift_w.write_u64(22, 9999);
        let gift_bytes = gift_w.into_vec();

        let mut msg1 = WireWriter::new();
        msg1.write_string(1, "WebcastChatMessage");
        msg1.write_bytes(2, &chat_bytes);

        let mut msg2 = WireWriter::new();
        msg2.write_string(1, "WebcastGiftMessage");
        msg2.write_bytes(2, &gift_bytes);

        let mut resp_w = WireWriter::new();
        resp_w.write_bytes(1, &msg1.into_vec());
        resp_w.write_bytes(1, &msg2.into_vec());
        resp_w.write_string(5, "internal_ext_1");
        resp_w.write_u64(9, 1);
        let raw_resp = resp_w.into_vec();

        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&raw_resp).unwrap();
        let gz_bytes = gz.finish().unwrap();

        let mut frame_w = WireWriter::new();
        frame_w.write_u64(2, 9001);
        frame_w.write_string(6, "gzip");
        frame_w.write_string(7, "msg");
        frame_w.write_bytes(8, &gz_bytes);

        let frame = decode_push_frame(&frame_w.into_vec()).unwrap();
        let payload = decompress_frame_payload(&frame);
        let resp = decode_response(&payload).unwrap();
        assert!(resp.need_ack);
        assert_eq!(resp.internal_ext, "internal_ext_1");
        assert_eq!(resp.messages.len(), 2);

        match decode_live_message(&resp.messages[0]).unwrap() {
            DecodedLiveMessage::Chat { user, content } => {
                assert_eq!(user.id, "10086");
                assert_eq!(user.nickname, "测试观众");
                assert_eq!(content, "医生你好，怎么挂号");
            }
            other => panic!("unexpected: {other:?}"),
        }

        match decode_live_message(&resp.messages[1]).unwrap() {
            DecodedLiveMessage::Gift {
                gift_id,
                gift_name,
                diamond_count,
                combo_count,
                repeat_end,
                ..
            } => {
                assert_eq!(gift_id, 777);
                assert_eq!(gift_name, "比心");
                assert_eq!(diamond_count, 199);
                assert_eq!(combo_count, 3);
                assert!(repeat_end);
            }
            other => panic!("unexpected: {other:?}"),
        }
    }
}
