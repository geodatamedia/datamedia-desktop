use std::path::Path;

use aes::Aes128;
use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};

use crate::error::DownloadError;

/// 使用调用方提供的 16 字节内容密钥执行标准 AES-128-CTR 媒体样本解密。
pub fn decrypt_sample(key: &[u8; 16], nonce: &[u8], cipher: &[u8]) -> Result<Vec<u8>, DownloadError> {
    if nonce.len() < 8 {
        return Err(DownloadError::Message("样本随机数长度无效".into()));
    }
    if cipher.is_empty() {
        return Ok(Vec::new());
    }
    let aes = Aes128::new_from_slice(key).map_err(|error| DownloadError::Message(error.to_string()))?;
    let blocks = cipher.len().div_ceil(16);
    let mut plain = vec![0u8; cipher.len()];
    for block_index in 0..blocks {
        let mut counter = [0u8; 16];
        counter[..8].copy_from_slice(&nonce[..8]);
        counter[8..].copy_from_slice(&(block_index as u64).to_be_bytes());
        let mut block = GenericArray::clone_from_slice(&counter);
        aes.encrypt_block(&mut block);
        let start = block_index * 16;
        let end = (start + 16).min(cipher.len());
        for (offset, cipher_byte) in cipher[start..end].iter().enumerate() {
            plain[start + offset] = cipher_byte ^ block[offset];
        }
    }
    Ok(plain)
}

/// 使用调用方提供的 16 字节密钥对标准 AES-128-CTR ISO BMFF (MP4) 文件执行本地解密并还原编码标识。
pub fn decrypt_file(path: &Path, content_key: &str) -> Result<(), DownloadError> {
    let key = parse_key(content_key)?;
    let mut data = std::fs::read(path).map_err(|error| DownloadError::Message(error.to_string()))?;
    let decoded = decrypt_mp4(&mut data, &key)?;
    let temp = path.with_extension("decrypting");
    std::fs::write(&temp, decoded).map_err(|error| DownloadError::Message(error.to_string()))?;
    std::fs::rename(&temp, path).map_err(|error| DownloadError::Message(error.to_string()))?;
    Ok(())
}

fn parse_key(content_key: &str) -> Result<[u8; 16], DownloadError> {
    if content_key.len() != 32 || !content_key.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(DownloadError::Message("片源解密密钥格式无效".into()));
    }
    let mut key = [0u8; 16];
    for (index, chunk) in content_key.as_bytes().chunks(2).enumerate() {
        key[index] = u8::from_str_radix(std::str::from_utf8(chunk).unwrap_or(""), 16)
            .map_err(|_| DownloadError::Message("片源解密密钥格式无效".into()))?;
    }
    Ok(key)
}

#[derive(Clone)]
struct Box {
    typ: String,
    off: usize,
    size: usize,
    hdr: usize,
    children: Option<Vec<Box>>,
}

fn decrypt_mp4(data: &mut [u8], key: &[u8; 16]) -> Result<Vec<u8>, DownloadError> {
    let top = parse_boxes(data, 0, data.len());
    let moov = top
        .iter()
        .find(|item| item.typ == "moov")
        .cloned()
        .ok_or_else(|| DownloadError::Message("MP4 缺少 moov".into()))?;
    decrypt_samples(data, &top, key)?;
    let mut rebuilt = rebuild_moov(data, &moov)?;
    let delta = moov.size.saturating_sub(rebuilt.len());
    shift_chunk_offsets(&mut rebuilt, moov.off + moov.size, delta);
    let mut out = Vec::with_capacity(data.len());
    let mut offset = 0;
    while offset + 8 <= data.len() {
        let (size, hdr) = box_size(data, offset, data.len()).ok_or_else(|| DownloadError::Message("MP4 结构损坏".into()))?;
        let typ = std::str::from_utf8(&data[offset + 4..offset + 8]).unwrap_or("");
        if typ == "moov" {
            out.extend_from_slice(&rebuilt);
        } else {
            out.extend_from_slice(&data[offset..offset + size]);
        }
        offset += size;
        let _ = hdr;
    }
    Ok(out)
}

fn shift_chunk_offsets(moov: &mut [u8], threshold: usize, delta: usize) {
    if delta == 0 {
        return;
    }
    fn walk(data: &mut [u8], start: usize, end: usize, threshold: usize, delta: usize) {
        let boxes = parse_boxes(data, start, end);
        for item in boxes {
            if item.typ == "stco" {
                let count = read_u32(data, item.off + 12).unwrap_or(0) as usize;
                for index in 0..count {
                    let at = item.off + 16 + index * 4;
                    let value = read_u32(data, at).unwrap_or(0) as usize;
                    if value >= threshold && value >= delta {
                        write_u32(data, at, (value - delta) as u32);
                    }
                }
            }
            if item.children.is_some() {
                walk(data, item.off + item.hdr, item.off + item.size, threshold, delta);
            }
        }
    }
    walk(moov, 0, moov.len(), threshold, delta);
}

fn decrypt_samples(data: &mut [u8], top: &[Box], key: &[u8; 16]) -> Result<(), DownloadError> {
    for stbl in walk(top).filter(|item| item.typ == "stbl") {
        let children = stbl.children.as_deref().unwrap_or(&[]);
        let Some(stsz) = children.iter().find(|item| item.typ == "stsz") else { continue };
        let Some(stco) = children.iter().find(|item| item.typ == "stco") else { continue };
        let Some(stsc) = children.iter().find(|item| item.typ == "stsc") else { continue };
        let senc = children.iter().find(|item| item.typ == "senc");
        let sample_size = read_u32(data, stsz.off + 12)?;
        let sample_count = read_u32(data, stsz.off + 16)? as usize;
        let sizes = if sample_size == 0 {
            (0..sample_count).map(|index| read_u32(data, stsz.off + 20 + index * 4)).collect::<Result<Vec<_>, _>>()?
        } else {
            vec![sample_size; sample_count]
        };
        let chunk_count = read_u32(data, stco.off + 12)? as usize;
        let chunk_offsets = (0..chunk_count)
            .map(|index| read_u32(data, stco.off + 16 + index * 4).map(|value| value as usize))
            .collect::<Result<Vec<_>, _>>()?;
        let row_count = read_u32(data, stsc.off + 12)? as usize;
        let mut rows = Vec::new();
        for index in 0..row_count {
            let base = stsc.off + 16 + index * 12;
            rows.push((read_u32(data, base)?, read_u32(data, base + 4)?));
        }
        let mut per_chunk = vec![1u32; chunk_count];
        for (index, (first, per)) in rows.iter().enumerate() {
            let next = rows.get(index + 1).map(|row| row.0).unwrap_or(chunk_count as u32 + 1);
            for chunk in (*first as usize).saturating_sub(1)..(next as usize).saturating_sub(1) {
                if let Some(slot) = per_chunk.get_mut(chunk) {
                    *slot = *per;
                }
            }
        }
        let mut ivs = Vec::new();
        if let Some(senc) = senc {
            let count = read_u32(data, senc.off + 12)? as usize;
            for index in 0..count {
                let start = senc.off + 16 + index * 8;
                if start + 8 <= data.len() {
                    ivs.push(data[start..start + 8].to_vec());
                }
            }
        }
        let mut sample = 0usize;
        for (chunk, offset) in chunk_offsets.iter().enumerate() {
            let mut cursor = *offset;
            for _ in 0..per_chunk[chunk] {
                if sample >= sizes.len() {
                    break;
                }
                let size = sizes[sample] as usize;
                if sample < ivs.len() && cursor + size <= data.len() {
                    let plain = decrypt_sample(key, &ivs[sample], &data[cursor..cursor + size])?;
                    data[cursor..cursor + size].copy_from_slice(&plain);
                }
                cursor += size;
                sample += 1;
            }
        }
    }
    Ok(())
}

fn rebuild_moov(data: &[u8], moov: &Box) -> Result<Vec<u8>, DownloadError> {
    fn prune(data: &[u8], item: &Box) -> Result<Vec<u8>, DownloadError> {
        if item.typ == "stsd" {
            return rewrite_stsd(data, item);
        }
        let Some(children) = item.children.as_ref() else {
            return Ok(data[item.off..item.off + item.size].to_vec());
        };
        let mut body = Vec::new();
        for child in children {
            if matches!(child.typ.as_str(), "senc" | "saio" | "saiz" | "sgpd" | "sbgp") {
                continue;
            }
            body.extend(prune(data, child)?);
        }
        let mut header = data[item.off..item.off + item.hdr].to_vec();
        write_box_size(&mut header, item.hdr,  item.hdr + body.len())?;
        header.extend(body);
        Ok(header)
    }
    prune(data, moov)
}

fn rewrite_stsd(data: &[u8], item: &Box) -> Result<Vec<u8>, DownloadError> {
    let content = item.off + 8;
    let count = read_u32(data, content + 4)? as usize;
    let mut cursor = content + 8;
    let mut entries = Vec::new();
    for _ in 0..count {
        let size = read_u32(data, cursor)? as usize;
        if cursor + size > data.len() {
            return Err(DownloadError::Message("stsd 条目损坏".into()));
        }
        let typ = std::str::from_utf8(&data[cursor + 4..cursor + 8]).unwrap_or("");
        if typ == "encv" || typ == "enca" {
            let header_size = if typ == "encv" { 78 } else { 28 };
            let children = parse_boxes(data, cursor + 8 + header_size, cursor + size);
            let new_type = if typ == "encv" { visual_type(data, &children)? } else { "mp4a" };
            let mut entry = vec![0u8; 8 + header_size];
            entry[4..8].copy_from_slice(new_type.as_bytes());
            entry[8..].copy_from_slice(&data[cursor + 8..cursor + 8 + header_size]);
            for child in children.iter().filter(|child| child.typ != "sinf") {
                entry.extend_from_slice(&data[child.off..child.off + child.size]);
            }
            let entry_len = entry.len() as u32;
            write_u32(&mut entry, 0, entry_len);
            entries.push(entry);
        } else {
            entries.push(data[cursor..cursor + size].to_vec());
        }
        cursor += size;
    }
    let mut header = data[item.off..content + 8].to_vec();
    write_u32(&mut header, 12, entries.len() as u32);
    for entry in entries {
        header.extend(entry);
    }
    let header_len = header.len() as u32;
    write_u32(&mut header, 0, header_len);
    Ok(header)
}

fn visual_type(data: &[u8], children: &[Box]) -> Result<&'static str, DownloadError> {
    let sinf = children.iter().find(|child| child.typ == "sinf");
    let original = sinf.and_then(|item| {
        parse_boxes(data, item.off + item.hdr, item.off + item.size)
            .into_iter()
            .find(|child| child.typ == "frma" && child.size == child.hdr + 4)
            .and_then(|frma| std::str::from_utf8(&data[frma.off + frma.hdr..frma.off + frma.hdr + 4]).ok())
            .map(str::to_string)
    });
    let avc = children.iter().any(|child| child.typ == "avcC");
    let hevc = children.iter().any(|child| child.typ == "hvcC");
    let guessed = original.or_else(|| {
        if avc && !hevc { Some("avc1".into()) } else if hevc && !avc { Some("hvc1".into()) } else { None }
    });
    match guessed.as_deref() {
        Some("avc1" | "avc3") if avc && !hevc => Ok(if guessed.as_deref() == Some("avc3") { "avc3" } else { "avc1" }),
        Some("hvc1" | "hev1") if hevc && !avc => Ok(if guessed.as_deref() == Some("hev1") { "hev1" } else { "hvc1" }),
        _ => Err(DownloadError::Message("无法确定加密视频的原始编码".into())),
    }
}

fn parse_boxes(data: &[u8], start: usize, end: usize) -> Vec<Box> {
    let mut boxes = Vec::new();
    let mut offset = start;
    while offset + 8 <= end {
        let Some((size, hdr)) = box_size(data, offset, end) else { break };
        let typ = String::from_utf8_lossy(&data[offset + 4..offset + 8]).into_owned();
        let children = if matches!(typ.as_str(), "moov" | "trak" | "mdia" | "minf" | "stbl" | "edts" | "dinf" | "udta" | "meta") {
            Some(parse_boxes(data, offset + hdr, offset + size))
        } else {
            None
        };
        boxes.push(Box { typ, off: offset, size, hdr, children });
        offset += size;
    }
    boxes
}

fn walk(boxes: &[Box]) -> impl Iterator<Item = &Box> {
    let mut pending: Vec<&Box> = boxes.iter().rev().collect();
    std::iter::from_fn(move || {
        let item = pending.pop()?;
        if let Some(children) = item.children.as_ref() {
            pending.extend(children.iter().rev());
        }
        Some(item)
    })
}

fn box_size(data: &[u8], offset: usize, end: usize) -> Option<(usize, usize)> {
    let mut size = u32::from_be_bytes(data.get(offset..offset + 4)?.try_into().ok()?) as usize;
    let mut hdr = 8;
    if size == 1 {
        size = usize::try_from(u64::from_be_bytes(data.get(offset + 8..offset + 16)?.try_into().ok()?)).ok()?;
        hdr = 16;
    } else if size == 0 {
        size = end - offset;
    }
    if size < hdr || offset + size > end {
        return None;
    }
    Some((size, hdr))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, DownloadError> {
    let bytes = data.get(offset..offset + 4).ok_or_else(|| DownloadError::Message("MP4 字段越界".into()))?;
    Ok(u32::from_be_bytes(bytes.try_into().unwrap()))
}

fn write_u32(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

fn write_box_size(header: &mut [u8], hdr: usize, total: usize) -> Result<(), DownloadError> {
    if hdr == 8 {
        write_u32(header, 0, u32::try_from(total).map_err(|_| DownloadError::Message("MP4 盒子过大".into()))?);
    } else {
        write_u32(header, 0, 1);
        header[8..16].copy_from_slice(&(total as u64).to_be_bytes());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_roundtrip_uses_counter_blocks() {
        let key = [7u8; 16];
        let nonce = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let plain = b"hello-cenc-sample";
        let cipher = decrypt_sample(&key, &nonce, plain).unwrap();
        let back = decrypt_sample(&key, &nonce, &cipher).unwrap();
        assert_eq!(back, plain);
    }
}
