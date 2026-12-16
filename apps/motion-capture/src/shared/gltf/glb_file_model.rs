use serde_json::{json, Map, Value};

/// The first four bytes of a GLB file ("glTF").
const MAGIC: u32 = 0x4654_6C67;
const JSON_CHUNK: u32 = 0x4E4F_534A;
const BIN_CHUNK: u32 = 0x004E_4942;
/// `bufferView.target` for vertex data.
pub const ARRAY_BUFFER: u32 = 34962;
/// `bufferView.target` for indices.
pub const ELEMENT_ARRAY_BUFFER: u32 = 34963;

/// A glTF 2.0 file in its binary form (GLB): the JSON document and the one binary buffer it uses.
#[derive(Debug, Clone, PartialEq)]
pub struct Glb {
    pub json: Value,
    pub bin: Vec<u8>,
}

impl Glb {
    /// An empty glTF 2.0 document.
    pub fn new() -> Glb {
        Glb {
            json: json!({ "asset": { "version": "2.0", "generator": "loomgic motion-capture" } }),
            bin: Vec::new(),
        }
    }

    /// Reads a GLB file.
    ///
    /// # Errors
    ///
    /// A message when the bytes are not a GLB file of version 2 or its JSON does not parse.
    pub fn parse(bytes: &[u8]) -> Result<Glb, String> {
        let word = |at: usize| -> Result<u32, String> {
            bytes
                .get(at..at + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .ok_or_else(|| "the file ends too early".to_string())
        };
        if word(0)? != MAGIC {
            return Err("it is not a GLB file (a .glb glTF 2.0 model)".into());
        }
        if word(4)? != 2 {
            return Err("only glTF 2.0 is read".into());
        }
        let mut at = 12;
        let (mut json, mut bin) = (None, Vec::new());
        while at + 8 <= bytes.len() {
            let (length, kind) = (word(at)? as usize, word(at + 4)?);
            let body = bytes
                .get(at + 8..at + 8 + length)
                .ok_or("a chunk runs past the end of the file")?;
            match kind {
                JSON_CHUNK => {
                    json = Some(
                        serde_json::from_slice::<Value>(body)
                            .map_err(|error| format!("its JSON does not parse: {error}"))?,
                    );
                }
                BIN_CHUNK => bin = body.to_vec(),
                _ => {}
            }
            at += 8 + length;
        }
        let json = json.ok_or("it has no JSON chunk")?;
        Ok(Glb { json, bin })
    }

    /// The file's bytes: the header, the JSON chunk (padded with spaces) and the binary chunk
    /// (padded with zeros). The buffer's length is set to the binary chunk's.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut json = self.json.clone();
        let mut bin = self.bin.clone();
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        if !bin.is_empty() {
            json["buffers"] = json!([{ "byteLength": bin.len() }]);
        }
        let mut text = serde_json::to_vec(&json).unwrap_or_default();
        while !text.len().is_multiple_of(4) {
            text.push(b' ');
        }
        let total = 12 + 8 + text.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
        let mut out = Vec::with_capacity(total);
        for word in [MAGIC, 2, total as u32, text.len() as u32, JSON_CHUNK] {
            out.extend(word.to_le_bytes());
        }
        out.extend(&text);
        if !bin.is_empty() {
            out.extend((bin.len() as u32).to_le_bytes());
            out.extend(BIN_CHUNK.to_le_bytes());
            out.extend(&bin);
        }
        out
    }

    /// Adds `value` to the list `name` of the document and gives its place.
    pub fn push(&mut self, name: &str, value: Value) -> usize {
        let root = self.json.as_object_mut().expect("a glTF document is an object");
        let list = root
            .entry(name)
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .expect("a glTF list is an array");
        list.push(value);
        list.len() - 1
    }

    /// Adds float data as a buffer view and an accessor of `kind` (`SCALAR`, `VEC3`, `VEC4`), with
    /// its minimum and maximum when `bounds` is true (glTF needs them for positions and animation
    /// times).
    ///
    /// # Returns
    ///
    /// The accessor's place.
    pub fn add_floats(&mut self, data: &[f32], kind: &str, target: Option<u32>, bounds: bool) -> usize {
        let width = match kind {
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            _ => 1,
        };
        let view = self.add_view(data.iter().flat_map(|v| v.to_le_bytes()).collect(), target);
        let mut accessor = Map::new();
        accessor.insert("bufferView".into(), json!(view));
        accessor.insert("componentType".into(), json!(5126));
        accessor.insert("count".into(), json!(data.len() / width));
        accessor.insert("type".into(), json!(kind));
        if bounds {
            let (mut min, mut max) = (vec![f32::MAX; width], vec![f32::MIN; width]);
            for chunk in data.chunks(width) {
                for (k, &v) in chunk.iter().enumerate() {
                    min[k] = min[k].min(v);
                    max[k] = max[k].max(v);
                }
            }
            accessor.insert("min".into(), json!(min));
            accessor.insert("max".into(), json!(max));
        }
        self.push("accessors", Value::Object(accessor))
    }

    /// Adds triangle indices as a buffer view and an accessor.
    pub fn add_indices(&mut self, data: &[u16]) -> usize {
        let view = self.add_view(
            data.iter().flat_map(|v| v.to_le_bytes()).collect(),
            Some(ELEMENT_ARRAY_BUFFER),
        );
        self.push(
            "accessors",
            json!({ "bufferView": view, "componentType": 5123, "count": data.len(), "type": "SCALAR" }),
        )
    }

    /// Reads the float accessor `at` (any of `SCALAR` to `MAT4`) as numbers, row after row.
    ///
    /// # Errors
    ///
    /// A message when the accessor is not plain floats in this file's buffer.
    #[cfg(test)]
    pub fn floats(&self, at: usize) -> Result<Vec<f32>, String> {
        let accessor = &self.json["accessors"][at];
        if accessor["componentType"].as_u64() != Some(5126) {
            return Err(format!("accessor {at} is not floats"));
        }
        let width = match accessor["type"].as_str() {
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") | Some("MAT2") => 4,
            Some("MAT3") => 9,
            Some("MAT4") => 16,
            _ => 1,
        };
        let count = accessor["count"].as_u64().unwrap_or(0) as usize;
        let view = &self.json["bufferViews"][accessor["bufferView"].as_u64().ok_or("no buffer view")? as usize];
        let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
            + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = view["byteStride"].as_u64().map_or(width * 4, |s| s as usize);
        let mut out = Vec::with_capacity(count * width);
        for row in 0..count {
            for k in 0..width {
                let at = start + row * stride + k * 4;
                let b = self.bin.get(at..at + 4).ok_or("an accessor runs past the buffer")?;
                out.push(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            }
        }
        Ok(out)
    }

    fn add_view(&mut self, mut bytes: Vec<u8>, target: Option<u32>) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        let length = bytes.len();
        self.bin.append(&mut bytes);
        let mut view = json!({ "buffer": 0, "byteOffset": offset, "byteLength": length });
        if let Some(target) = target {
            view["target"] = json!(target);
        }
        self.push("bufferViews", view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_written_reads_back_the_same() {
        let mut glb = Glb::new();
        let at = glb.add_floats(&[1.0, 2.0, 3.0, -1.0, 0.5, 9.0], "VEC3", Some(ARRAY_BUFFER), true);
        glb.add_indices(&[0, 1, 0]);
        let bytes = glb.to_bytes();
        assert_eq!(bytes.len() % 4, 0);
        let back = Glb::parse(&bytes).unwrap();
        assert_eq!(back.floats(at).unwrap(), vec![1.0, 2.0, 3.0, -1.0, 0.5, 9.0]);
        assert_eq!(back.json["accessors"][at]["max"], json!([1.0, 2.0, 9.0]));
        assert!(Glb::parse(b"not a model at all").is_err());
    }
}
