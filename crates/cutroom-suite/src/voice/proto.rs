//! The messages of the audio engine's `ot_engine.v1.MediaService/{Denoise,Separate}` calls, with only the fields
//! cutroom sends or reads (protobuf skips the rest). Written from the engine's proto, not yet merged there
//! (UNVERIFIED against a running engine); field numbers must follow `engine/proto/ot_engine/v1/engine.proto`.
//! prost's documented derive on hand-written types: <https://docs.rs/prost/0.14.6/prost/#serializing-existing-types>.

/// `Priority.PRIORITY_INTERACTIVE`: a person is waiting.
pub const PRIORITY_INTERACTIVE: i32 = 1;
/// `AudioExportFormat.AUDIO_EXPORT_FORMAT_WAV`: 16-bit PCM at the source's rate and channels.
pub const FORMAT_WAV: i32 = 2;
/// `AudioPart.AUDIO_PART_TARGET`: the sound asked for.
pub const PART_TARGET: i32 = 1;
/// `AudioPart.AUDIO_PART_RESIDUAL`: everything else.
pub const PART_RESIDUAL: i32 = 2;

/// Where the engine reads the media from.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct Source {
    /// Exactly one location; cutroom uses the shared folder.
    #[prost(oneof = "Location", tags = "2")]
    pub location: Option<Location>,
}

/// The location of a [`Source`].
#[derive(Clone, PartialEq, ::prost::Oneof)]
pub enum Location {
    /// A file under the engine's `scratch.root`.
    #[prost(string, tag = "2")]
    ScratchPath(String),
}

/// What to clean.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct DenoiseRequest {
    /// The media file's public UUID.
    #[prost(string, tag = "1")]
    pub file_ref: String,
    /// Where to read it.
    #[prost(message, optional, tag = "2")]
    pub source: Option<Source>,
    /// The format of the answer.
    #[prost(int32, tag = "6")]
    pub audio_format: i32,
    /// Admission class.
    #[prost(int32, tag = "8")]
    pub priority: i32,
    /// The features the populated fields need.
    #[prost(string, repeated, tag = "10")]
    pub required_features: Vec<String>,
    /// How much of the cleaned sound to take, 0 to 1; unset is 1.
    #[prost(float, optional, tag = "12")]
    pub strength: Option<f32>,
}

/// Progress, or the next bytes of the cleaned file.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct DenoiseResponse {
    /// 0 to 1, on progress messages.
    #[prost(double, optional, tag = "1")]
    pub fraction: Option<f64>,
    /// The next bytes.
    #[prost(bytes = "vec", tag = "2")]
    pub data: Vec<u8>,
    /// The last chunk, which carries the totals.
    #[prost(bool, tag = "3")]
    pub last: bool,
    /// Size of the file.
    #[prost(uint64, tag = "4")]
    pub bytes: u64,
    /// Hex SHA-256 of the file.
    #[prost(string, tag = "5")]
    pub sha256: String,
}

/// What to separate.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct SeparateRequest {
    /// The media file's public UUID.
    #[prost(string, tag = "1")]
    pub file_ref: String,
    /// Where to read it.
    #[prost(message, optional, tag = "2")]
    pub source: Option<Source>,
    /// The sound to keep, in English, at most 200 characters.
    #[prost(string, tag = "5")]
    pub prompt: String,
    /// Also return what is left without the sound.
    #[prost(bool, tag = "10")]
    pub residual: bool,
    /// The format of the answers.
    #[prost(int32, tag = "12")]
    pub audio_format: i32,
    /// Admission class.
    #[prost(int32, tag = "14")]
    pub priority: i32,
    /// The features the populated fields need.
    #[prost(string, repeated, tag = "16")]
    pub required_features: Vec<String>,
}

/// Progress, or the next bytes of one of the files; each file has its own last chunk.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct SeparateResponse {
    /// 0 to 1, on progress messages.
    #[prost(double, optional, tag = "1")]
    pub fraction: Option<f64>,
    /// The file the bytes belong to.
    #[prost(int32, tag = "2")]
    pub part: i32,
    /// The next bytes.
    #[prost(bytes = "vec", tag = "3")]
    pub data: Vec<u8>,
    /// The file's last chunk.
    #[prost(bool, tag = "4")]
    pub last: bool,
    /// Size of the file.
    #[prost(uint64, tag = "5")]
    pub bytes: u64,
    /// Hex SHA-256 of the file.
    #[prost(string, tag = "6")]
    pub sha256: String,
}
