use serde_json::{json, Map, Value};
use std::ffi::c_void;

type DecodeResult<T> = std::result::Result<T, String>;

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"

/// Decodes a GLB file that uses `EXT_meshopt_compression` into a standard
/// uncompressed glTF 2.0 binary (`Ok(Some(bytes))`), or returns `Ok(None)` if
/// the GLB does not use `EXT_meshopt_compression`.
pub fn decode_glb_if_meshopt(data: &[u8]) -> DecodeResult<Option<Vec<u8>>> {
    if data.len() < 20 {
        return Ok(None);
    }
    let magic = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let version = u32::from_le_bytes(data[4..8].try_into().unwrap());
    if magic != GLB_MAGIC || version != 2 {
        return Ok(None);
    }

    let mut offset = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    let mut bin_slice: Option<&[u8]> = None;

    while offset + 8 <= data.len() {
        let chunk_len = u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap()) as usize;
        let chunk_type = u32::from_le_bytes(data[offset + 4..offset + 8].try_into().unwrap());
        offset += 8;
        if offset + chunk_len > data.len() {
            return Err("truncated GLB chunk".to_string());
        }
        let chunk_data = &data[offset..offset + chunk_len];
        match chunk_type {
            CHUNK_JSON if json_slice.is_none() => json_slice = Some(chunk_data),
            CHUNK_BIN if bin_slice.is_none() => bin_slice = Some(chunk_data),
            _ => {}
        }
        offset += chunk_len;
    }

    let json_bytes = json_slice.ok_or_else(|| "missing GLB JSON chunk".to_string())?;
    let mut root: Value =
        serde_json::from_slice(json_bytes).map_err(|e| format!("parse GLB JSON: {e}"))?;

    let uses_meshopt = has_extension_entry(root.get("extensionsUsed"))
        || has_extension_entry(root.get("extensionsRequired"));
    let any_bv_meshopt = root
        .get("bufferViews")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| {
            arr.iter().any(|bv| {
                bv.get("extensions")
                    .and_then(|e| e.get("EXT_meshopt_compression"))
                    .is_some()
            })
        });

    if !uses_meshopt && !any_bv_meshopt {
        return Ok(None);
    }

    let orig_bin = bin_slice.unwrap_or(&[]);
    let mut new_bin: Vec<u8> = Vec::with_capacity(orig_bin.len() * 3);

    if let Some(buffer_views) = root.get_mut("bufferViews").and_then(|v| v.as_array_mut()) {
        for (idx, bv_val) in buffer_views.iter_mut().enumerate() {
            let bv = bv_val
                .as_object_mut()
                .ok_or_else(|| format!("bufferView[{idx}] is not an object"))?;

            let ext_opt = bv
                .get_mut("extensions")
                .and_then(|e| e.as_object_mut())
                .and_then(|exts| exts.remove("EXT_meshopt_compression"));

            // Clean up empty "extensions" object on bufferView
            if bv
                .get("extensions")
                .and_then(|e| e.as_object())
                .is_some_and(|m| m.is_empty())
            {
                bv.remove("extensions");
            }

            if let Some(ext_val) = ext_opt {
                let ext = ext_val
                    .as_object()
                    .ok_or_else(|| format!("bufferView[{idx}] EXT_meshopt_compression invalid"))?;
                let src_off = ext.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let src_len = ext
                    .get("byteLength")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| format!("bufferView[{idx}] missing ext byteLength"))?
                    as usize;
                let stride = ext
                    .get("byteStride")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| format!("bufferView[{idx}] missing ext byteStride"))?
                    as usize;
                let count = ext
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| format!("bufferView[{idx}] missing ext count"))?
                    as usize;
                let mode = ext
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| format!("bufferView[{idx}] missing ext mode"))?;
                let filter = ext
                    .get("filter")
                    .and_then(|v| v.as_str())
                    .unwrap_or("NONE");

                if src_off + src_len > orig_bin.len() {
                    return Err(format!("bufferView[{idx}] meshopt slice out of range"));
                }
                let src = &orig_bin[src_off..src_off + src_len];
                let mut decoded = decode_meshopt_block(src, count, stride, mode, filter)
                    .map_err(|e| format!("decode bufferView[{idx}] ({mode}/{filter}): {e}"))?;

                while new_bin.len() % 4 != 0 {
                    new_bin.push(0);
                }
                let new_off = new_bin.len();
                let new_len = decoded.len();
                new_bin.append(&mut decoded);

                bv.insert("buffer".to_string(), json!(0));
                bv.insert("byteOffset".to_string(), json!(new_off));
                bv.insert("byteLength".to_string(), json!(new_len));
                if mode == "ATTRIBUTES" {
                    bv.insert("byteStride".to_string(), json!(stride));
                }
            } else {
                // Non-compressed bufferView (e.g. embedded PNG images or standard accessors)
                let buf_idx = bv.get("buffer").and_then(|v| v.as_u64()).unwrap_or(0);
                let src_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let src_len = bv.get("byteLength").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                if buf_idx == 0 && src_off + src_len <= orig_bin.len() {
                    while new_bin.len() % 4 != 0 {
                        new_bin.push(0);
                    }
                    let new_off = new_bin.len();
                    new_bin.extend_from_slice(&orig_bin[src_off..src_off + src_len]);
                    bv.insert("buffer".to_string(), json!(0));
                    bv.insert("byteOffset".to_string(), json!(new_off));
                    bv.insert("byteLength".to_string(), json!(src_len));
                }
            }
        }
    }

    if let Some(root_obj) = root.as_object_mut() {
        strip_meshopt_from_root(root_obj, new_bin.len());
    }

    let mut out_json = serde_json::to_vec(&root).map_err(|e| e.to_string())?;
    while out_json.len() % 4 != 0 {
        out_json.push(b' ');
    }
    while new_bin.len() % 4 != 0 {
        new_bin.push(0);
    }

    let total_len = 12 + 8 + out_json.len() + if new_bin.is_empty() { 0 } else { 8 + new_bin.len() };
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(&GLB_MAGIC.to_le_bytes());
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(out_json.len() as u32).to_le_bytes());
    glb.extend_from_slice(&CHUNK_JSON.to_le_bytes());
    glb.extend_from_slice(&out_json);
    if !new_bin.is_empty() {
        glb.extend_from_slice(&(new_bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&CHUNK_BIN.to_le_bytes());
        glb.extend_from_slice(&new_bin);
    }

    Ok(Some(glb))
}

fn has_extension_entry(arr: Option<&Value>) -> bool {
    arr.and_then(|v| v.as_array()).is_some_and(|list| {
        list.iter()
            .any(|v| v.as_str() == Some("EXT_meshopt_compression"))
    })
}

fn strip_meshopt_from_root(root: &mut Map<String, Value>, bin_len: usize) {
    root.insert("buffers".to_string(), json!([{ "byteLength": bin_len }]));

    for key in ["extensionsUsed", "extensionsRequired"] {
        if let Some(arr) = root.get_mut(key).and_then(|v| v.as_array_mut()) {
            arr.retain(|v| v.as_str() != Some("EXT_meshopt_compression"));
            if arr.is_empty() {
                root.remove(key);
            }
        }
    }
}

fn decode_meshopt_block(
    src: &[u8],
    count: usize,
    stride: usize,
    mode: &str,
    filter: &str,
) -> DecodeResult<Vec<u8>> {
    let out_len = count
        .checked_mul(stride)
        .ok_or_else(|| "size overflow".to_string())?;
    let mut dst = vec![0u8; out_len];
    if count == 0 {
        return Ok(dst);
    }

    let rc = unsafe {
        match mode {
            "ATTRIBUTES" => meshopt::ffi::meshopt_decodeVertexBuffer(
                dst.as_mut_ptr() as *mut c_void,
                count,
                stride,
                src.as_ptr(),
                src.len(),
            ),
            "TRIANGLES" => meshopt::ffi::meshopt_decodeIndexBuffer(
                dst.as_mut_ptr() as *mut c_void,
                count,
                stride,
                src.as_ptr(),
                src.len(),
            ),
            "INDICES" => meshopt::ffi::meshopt_decodeIndexSequence(
                dst.as_mut_ptr() as *mut c_void,
                count,
                stride,
                src.as_ptr(),
                src.len(),
            ),
            other => return Err(format!("unsupported meshopt mode: {other}")),
        }
    };
    if rc != 0 {
        return Err(format!("meshopt decode failed with code {rc}"));
    }

    if !matches!(filter, "NONE" | "") {
        return Err(format!("unsupported meshopt filter: {filter}"));
    }

    Ok(dst)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn decodes_real_pb_meshopt_glbs_cleanly() {
        let base = Path::new(r"E:\Private Server\PB\staged-assets-mobile\assets");
        if !base.exists() {
            return;
        }
        for rel in [
            "maps/nstation/visual.glb",
            "chars/bella/model.glb",
            "chars/swat_male/arms_1pv.glb",
            "weapons/models/aug_a3.glb",
        ] {
            let full = base.join(rel);
            let raw = std::fs::read(&full).expect("read glb");
            let decoded = decode_glb_if_meshopt(&raw)
                .expect("decode ok")
                .expect("was meshopt glb");
            assert!(decoded.len() > raw.len());
            // Re-running on decoded output must report None (extension stripped)
            assert!(decode_glb_if_meshopt(&decoded)
                .expect("re-parse ok")
                .is_none());
        }
    }
}
