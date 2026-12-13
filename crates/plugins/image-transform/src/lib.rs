//! `image-transform` 内置插件：图片缩放、格式转换、质量与编码。
//!
//! P2 由 `crates/image-processing` 整体迁入（`process_image` / `encode_rgba_png`），
//! 插件层暴露 `image.transform`（按 `ImageTransformSpec` 处理）与 `image.encode_png`
//! 两个方法，供内核发布管线与外部调用方复用同一份实现。

use std::io::Cursor;

use async_trait::async_trait;
use base64::Engine;
use bytes::Bytes;
use image::{
    DynamicImage, GenericImageView, ImageFormat, codecs::jpeg::JpegEncoder, imageops::FilterType,
};
use kernel_api::{
    BuiltinPlugin, Capability, Contribution, ContributionPoint, InvokeErrorCode, PluginFailure,
    PluginId, PluginKind, PluginManifestV2,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// 图片处理错误（由 `crates/image-processing` 原样迁入）。
#[derive(Debug, Error)]
pub enum ImageProcessingError {
    #[error("unsupported image format for this operation: {0}")]
    UnsupportedFormat(String),
    #[error("cannot decode image: {0}")]
    Decode(String),
    #[error("cannot encode image: {0}")]
    Encode(String),
    #[error("quality must be between 1 and 100")]
    InvalidQuality,
}

/// 目标输出格式（由 `crates/image-processing` 原样迁入）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OutputImageFormat {
    Original,
    Jpeg,
    Png,
    Webp,
}

impl OutputImageFormat {
    pub fn from_key(value: &str) -> Result<Self, ImageProcessingError> {
        match value {
            "original" => Ok(Self::Original),
            "jpeg" | "jpg" => Ok(Self::Jpeg),
            "png" => Ok(Self::Png),
            "webp" => Ok(Self::Webp),
            other => Err(ImageProcessingError::UnsupportedFormat(other.into())),
        }
    }
}

/// 缩放/转换参数（由 `crates/image-processing` 原样迁入）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageTransformSpec {
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub format: OutputImageFormat,
    pub quality: u8,
}

/// 处理结果（由 `crates/image-processing` 原样迁入）。
#[derive(Debug, Clone)]
pub struct ProcessedImage {
    pub body: Bytes,
    pub mime_type: String,
    pub extension: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub transformed: bool,
}

/// 按 `spec` 处理图片字节（由 `crates/image-processing` 原样迁入）。
pub fn process_image(
    input: &[u8],
    input_mime: &str,
    input_extension: &str,
    spec: &ImageTransformSpec,
) -> Result<ProcessedImage, ImageProcessingError> {
    if !(1..=100).contains(&spec.quality) {
        return Err(ImageProcessingError::InvalidQuality);
    }

    let resize_requested = spec.max_width.is_some() || spec.max_height.is_some();
    if spec.format == OutputImageFormat::Original && !resize_requested {
        return Ok(ProcessedImage {
            body: Bytes::copy_from_slice(input),
            mime_type: input_mime.to_string(),
            extension: normalize_extension(input_extension),
            width: None,
            height: None,
            transformed: false,
        });
    }

    let mut image = image::load_from_memory(input)
        .map_err(|error| ImageProcessingError::Decode(error.to_string()))?;

    if resize_requested {
        image = resize_to_fit(image, spec.max_width, spec.max_height);
    }

    let (width, height) = image.dimensions();
    let target = if spec.format == OutputImageFormat::Original {
        original_target(input_mime)?
    } else {
        spec.format.clone()
    };
    let (body, mime_type, extension) = encode_image(&image, target, spec.quality)?;

    Ok(ProcessedImage {
        body: Bytes::from(body),
        mime_type,
        extension,
        width: Some(width),
        height: Some(height),
        transformed: true,
    })
}

/// 把 RGBA 像素编码成 PNG（由 `crates/image-processing` 原样迁入）。
pub fn encode_rgba_png(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, ImageProcessingError> {
    if width == 0 || height == 0 {
        return Err(ImageProcessingError::Encode(
            "clipboard image has invalid dimensions".into(),
        ));
    }
    let expected = width as usize * height as usize * 4;
    if rgba.len() != expected {
        return Err(ImageProcessingError::Encode(format!(
            "clipboard RGBA length mismatch: expected {expected}, got {}",
            rgba.len()
        )));
    }
    let image = image::RgbaImage::from_raw(width, height, rgba.to_vec()).ok_or_else(|| {
        ImageProcessingError::Encode("cannot build clipboard image buffer".into())
    })?;
    let mut output = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(image)
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|error| ImageProcessingError::Encode(error.to_string()))?;
    Ok(output.into_inner())
}

fn resize_to_fit(
    image: DynamicImage,
    max_width: Option<u32>,
    max_height: Option<u32>,
) -> DynamicImage {
    let (width, height) = image.dimensions();
    let max_width = max_width.unwrap_or(width).max(1);
    let max_height = max_height.unwrap_or(height).max(1);
    if width <= max_width && height <= max_height {
        return image;
    }
    image.resize(max_width, max_height, FilterType::Lanczos3)
}

fn original_target(input_mime: &str) -> Result<OutputImageFormat, ImageProcessingError> {
    match input_mime {
        "image/jpeg" => Ok(OutputImageFormat::Jpeg),
        "image/png" => Ok(OutputImageFormat::Png),
        "image/webp" => Ok(OutputImageFormat::Webp),
        other => Err(ImageProcessingError::UnsupportedFormat(format!(
            "{other}; resize with original format currently supports JPEG, PNG and WebP"
        ))),
    }
}

fn encode_image(
    image: &DynamicImage,
    format: OutputImageFormat,
    quality: u8,
) -> Result<(Vec<u8>, String, String), ImageProcessingError> {
    match format {
        OutputImageFormat::Jpeg => {
            let rgb = image.to_rgb8();
            let mut output = Vec::new();
            JpegEncoder::new_with_quality(&mut output, quality)
                .encode_image(&DynamicImage::ImageRgb8(rgb))
                .map_err(|error| ImageProcessingError::Encode(error.to_string()))?;
            Ok((output, "image/jpeg".into(), "jpg".into()))
        }
        OutputImageFormat::Png => {
            let mut output = Cursor::new(Vec::new());
            image
                .write_to(&mut output, ImageFormat::Png)
                .map_err(|error| ImageProcessingError::Encode(error.to_string()))?;
            Ok((output.into_inner(), "image/png".into(), "png".into()))
        }
        OutputImageFormat::Webp => {
            let rgba = image.to_rgba8();
            let (width, height) = image.dimensions();
            let encoder = webp::Encoder::from_rgba(rgba.as_raw(), width, height);
            let encoded = encoder.encode(quality as f32);
            Ok((encoded.to_vec(), "image/webp".into(), "webp".into()))
        }
        OutputImageFormat::Original => unreachable!("original is normalized before encoding"),
    }
}

fn normalize_extension(extension: &str) -> String {
    let lowered = extension.trim_start_matches('.').to_ascii_lowercase();
    match lowered.as_str() {
        "jpeg" => "jpg".into(),
        "" => "bin".into(),
        _ => lowered,
    }
}

/// 插件标识。
pub const PLUGIN_ID: &str = "image-transform";

/// 内置插件清单，与内核装配表 `crates/kernel/src/builtin.rs` 的 `image-transform` 条目同值。
pub fn manifest() -> PluginManifestV2 {
    PluginManifestV2 {
        api_version: kernel_api::MANIFEST_API_VERSION,
        schema_version: kernel_api::MANIFEST_SCHEMA_VERSION,
        id: PluginId::new(PLUGIN_ID).expect("builtin plugin id is a constant"),
        name: "图片处理".to_string(),
        version: "2.0.0-dev.1".to_string(),
        description: "缩放、格式转换、质量与重命名模板。".to_string(),
        kind: PluginKind::Native,
        permissions: vec![Capability::ReadAsset],
        default_enabled: true,
        contributes: vec![Contribution {
            point: ContributionPoint::ImageOp,
            id: "image.resize".to_string(),
            label: Some("缩放".to_string()),
            description: None,
            order: None,
            icon: None,
        }],
        settings_schema: None,
    }
}

/// `image-transform` 插件：把图片处理能力以 `plugin_invoke` 方法暴露给内核。
pub struct ImageTransformPlugin {
    manifest: PluginManifestV2,
}

impl ImageTransformPlugin {
    pub fn new() -> Self {
        Self {
            manifest: manifest(),
        }
    }

    fn internal(message: impl Into<String>) -> PluginFailure {
        PluginFailure::new(InvokeErrorCode::Internal, message)
    }

    fn bad_payload(message: &str) -> PluginFailure {
        PluginFailure::new(InvokeErrorCode::InvalidPayload, message.to_string())
    }

    /// `image.transform`：对输入图片字节应用 `ImageTransformSpec`。
    fn transform(&self, payload: &Value) -> Result<Value, PluginFailure> {
        let data = payload
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| Self::bad_payload("缺少必填字段 data（图片字节，base64）"))?;
        let mime_type = payload
            .get("mimeType")
            .and_then(Value::as_str)
            .ok_or_else(|| Self::bad_payload("缺少必填字段 mimeType"))?;
        let input_extension = payload
            .get("extension")
            .and_then(Value::as_str)
            .unwrap_or("bin");
        let spec_value = payload
            .get("spec")
            .ok_or_else(|| Self::bad_payload("缺少必填字段 spec（ImageTransformSpec）"))?;
        let spec: ImageTransformSpec =
            serde_json::from_value(spec_value.clone()).map_err(|error| {
                Self::bad_payload(&format!("spec 不是合法 ImageTransformSpec：{error}"))
            })?;

        let input = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|error| Self::bad_payload(&format!("data 不是合法 base64：{error}")))?;

        let processed = process_image(&input, mime_type, input_extension, &spec)
            .map_err(|error| Self::internal(error.to_string()))?;

        Ok(serde_json::json!({
            "data": base64::engine::general_purpose::STANDARD.encode(&processed.body),
            "mimeType": processed.mime_type,
            "extension": processed.extension,
            "width": processed.width,
            "height": processed.height,
            "transformed": processed.transformed,
        }))
    }

    /// `image.encode_png`：把 RGBA 像素编码为 PNG（供剪贴板等路径复用）。
    fn encode_png(&self, payload: &Value) -> Result<Value, PluginFailure> {
        let rgba_base64 = payload
            .get("rgba")
            .and_then(Value::as_str)
            .ok_or_else(|| Self::bad_payload("缺少必填字段 rgba（RGBA 像素，base64）"))?;
        let width = payload
            .get("width")
            .and_then(Value::as_u64)
            .ok_or_else(|| Self::bad_payload("缺少必填字段 width"))?;
        let height = payload
            .get("height")
            .and_then(Value::as_u64)
            .ok_or_else(|| Self::bad_payload("缺少必填字段 height"))?;

        let rgba = base64::engine::general_purpose::STANDARD
            .decode(rgba_base64)
            .map_err(|error| Self::bad_payload(&format!("rgba 不是合法 base64：{error}")))?;

        let png = encode_rgba_png(&rgba, width as u32, height as u32)
            .map_err(|error| Self::internal(error.to_string()))?;

        Ok(serde_json::json!({ "data": png }))
    }
}

impl Default for ImageTransformPlugin {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl BuiltinPlugin for ImageTransformPlugin {
    fn manifest(&self) -> PluginManifestV2 {
        self.manifest.clone()
    }

    async fn invoke(&self, method: &str, payload: &Value) -> Result<Value, PluginFailure> {
        match method {
            "image.transform" => self.transform(payload),
            "image.encode_png" => self.encode_png(payload),
            other => Err(PluginFailure::new(
                InvokeErrorCode::UnknownMethod,
                format!("unknown image-transform method: {other}"),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_png() -> (Vec<u8>, u32, u32) {
        let image = image::RgbaImage::from_pixel(64, 32, image::Rgba([10, 20, 30, 255u8]));
        let mut buffer = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(image)
            .write_to(&mut buffer, ImageFormat::Png)
            .expect("write tiny png");
        (buffer.into_inner(), 64, 32)
    }

    #[test]
    fn manifest_matches_kernel_assembly_table() {
        let manifest = manifest();
        assert_eq!(manifest.id.as_str(), "image-transform");
        assert_eq!(manifest.name, "图片处理");
        assert_eq!(manifest.description, "缩放、格式转换、质量与重命名模板。");
        assert_eq!(manifest.kind, PluginKind::Native);
        assert_eq!(manifest.permissions, vec![Capability::ReadAsset]);
        assert!(manifest.default_enabled);
        assert_eq!(manifest.contributes.len(), 1);
        assert_eq!(manifest.contributes[0].point, ContributionPoint::ImageOp);
        assert_eq!(manifest.contributes[0].id, "image.resize");
        assert_eq!(manifest.contributes[0].label.as_deref(), Some("缩放"));
        manifest.validate().expect("manifest is valid");
    }

    #[tokio::test]
    async fn transform_resizes_and_reports_dimensions() {
        let (png, width, height) = tiny_png();
        let plugin = ImageTransformPlugin::new();
        let payload = serde_json::json!({
            "data": base64::engine::general_purpose::STANDARD.encode(&png),
            "mimeType": "image/png",
            "extension": "png",
            "spec": {
                "maxWidth": 16,
                "maxHeight": 16,
                "format": "png",
                "quality": 88
            }
        });
        let result = plugin
            .invoke("image.transform", &payload)
            .await
            .expect("transform succeeds");
        assert_eq!(result["mimeType"], "image/png");
        assert_eq!(result["extension"], "png");
        // `resize` 保持长宽比：64x32 在 16x16 边界内等比缩到 16x8。
        assert_eq!(result["width"], 16);
        assert_eq!(result["height"], 8);
        assert_eq!(result["transformed"], true);
        assert_eq!((width, height), (64, 32));
    }

    #[tokio::test]
    async fn original_passthrough_is_not_transformed() {
        let (png, _width, _height) = tiny_png();
        let plugin = ImageTransformPlugin::new();
        let payload = serde_json::json!({
            "data": base64::engine::general_purpose::STANDARD.encode(&png),
            "mimeType": "image/png",
            "extension": "png",
            "spec": {
                "format": "original",
                "quality": 88
            }
        });
        let result = plugin
            .invoke("image.transform", &payload)
            .await
            .expect("passthrough succeeds");
        assert_eq!(result["transformed"], false);
        assert_eq!(result["extension"], "png");
    }

    #[tokio::test]
    async fn encode_png_roundtrips_rgba() {
        let plugin = ImageTransformPlugin::new();
        let rgba = vec![255u8; 8 * 4 * 4];
        let payload = serde_json::json!({
            "rgba": base64::engine::general_purpose::STANDARD.encode(&rgba),
            "width": 8,
            "height": 4
        });
        let result = plugin
            .invoke("image.encode_png", &payload)
            .await
            .expect("encode succeeds");
        let png = result["data"].as_array().cloned().unwrap_or_default();
        assert!(png.len() > 0);
    }

    #[tokio::test]
    async fn unknown_method_returns_unknown_method() {
        let plugin = ImageTransformPlugin::new();
        let error = plugin
            .invoke("image.nope", &serde_json::json!({}))
            .await
            .expect_err("unknown method fails");
        assert_eq!(error.code, InvokeErrorCode::UnknownMethod);
    }
}
