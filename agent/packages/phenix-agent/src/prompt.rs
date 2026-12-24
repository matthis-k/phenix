//! What a user sends in one turn.
use phenix_graph::Failure;
use phenix_storage::{Codec, Error, Result, Schema};
use std::sync::Arc;

/// A picture in a prompt. Cloning shares the bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct PromptImage {
    mime_type: String,
    data: Arc<[u8]>,
}

impl PromptImage {
    /// The formats that model providers accept.
    pub const MIME_TYPES: [&'static str; 4] =
        ["image/png", "image/jpeg", "image/gif", "image/webp"];
    pub const MAX_BYTES: usize = 5 * 1024 * 1024;

    pub fn new(mime_type: &str, data: impl Into<Arc<[u8]>>) -> std::result::Result<Self, Failure> {
        let data = data.into();
        if !Self::MIME_TYPES.contains(&mime_type) {
            return Err(Failure::application_message("unsupported image type"));
        }
        if data.is_empty() || data.len() > Self::MAX_BYTES {
            return Err(Failure::application_message("empty or oversized image"));
        }
        Ok(Self {
            mime_type: mime_type.into(),
            data,
        })
    }

    pub fn mime_type(&self) -> &str {
        &self.mime_type
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }
}

impl std::fmt::Debug for PromptImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "PromptImage({}, {} bytes)",
            self.mime_type,
            self.data.len()
        )
    }
}

/// The text of a prompt and its pictures, in the order the text mentions them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserPrompt {
    pub text: String,
    pub images: Vec<PromptImage>,
}

impl From<String> for UserPrompt {
    fn from(text: String) -> Self {
        Self {
            text,
            images: Vec::new(),
        }
    }
}

impl From<&str> for UserPrompt {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

/// Stores the pictures of one turn beside its journal record. The record keeps
/// its schema, so journals written before pictures existed stay readable, and
/// a tool call does not write the pictures again.
pub struct ImagesCodec;

impl Codec for ImagesCodec {
    type Value = Vec<PromptImage>;

    fn schema(&self) -> Schema {
        Schema {
            name: "agent.conversation.images".into(),
            revision: 1,
            structure: "list{mime_type:string,data:bytes}".into(),
            codec: "le64-length-framed".into(),
        }
    }

    fn encode(&self, images: &Vec<PromptImage>) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        for image in images {
            for part in [image.mime_type.as_bytes(), &image.data] {
                bytes.extend((part.len() as u64).to_le_bytes());
                bytes.extend(part);
            }
        }
        Ok(bytes)
    }

    fn decode(&self, mut bytes: &[u8]) -> Result<Vec<PromptImage>> {
        fn part<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
            let (length, rest) = bytes.split_first_chunk::<8>()?;
            let length = usize::try_from(u64::from_le_bytes(*length)).ok()?;
            let (part, rest) = rest.split_at_checked(length)?;
            *bytes = rest;
            Some(part)
        }
        let mut images = Vec::new();
        while !bytes.is_empty() {
            let image = part(&mut bytes)
                .and_then(|mime_type| std::str::from_utf8(mime_type).ok())
                .zip(part(&mut bytes))
                .and_then(|(mime_type, data)| PromptImage::new(mime_type, data).ok())
                .ok_or_else(|| Error::Codec("invalid stored images".into()))?;
            images.push(image);
        }
        Ok(images)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_images_round_trip_and_damage_is_rejected() {
        let images = vec![
            PromptImage::new("image/png", vec![0, 1, 2]).unwrap(),
            PromptImage::new("image/webp", vec![255]).unwrap(),
        ];
        let bytes = ImagesCodec.encode(&images).unwrap();
        assert_eq!(ImagesCodec.decode(&bytes).unwrap(), images);
        assert!(ImagesCodec.decode(&bytes[..bytes.len() - 1]).is_err());
        assert!(PromptImage::new("image/svg+xml", vec![1]).is_err());
        assert!(PromptImage::new("image/png", vec![]).is_err());
        assert!(PromptImage::new("image/png", vec![0; PromptImage::MAX_BYTES + 1]).is_err());
    }
}
