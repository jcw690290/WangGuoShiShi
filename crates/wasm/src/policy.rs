//! Experimental execution policy. Bump ID when changing observable limits.
pub const POLICY: &str = "wasmi-2.0.6-core32-draft2";
pub const PROFILE: &str = "wgss-core32-v1";
pub const ZIP: usize = 2_200_000;
pub const MANIFEST: usize = 32 * 1024;
pub const CODE: usize = 2 * 1024 * 1024;
pub const MODULES: usize = 64;
pub const DECLARATIONS: usize = 128;
pub const NAME: usize = 128;
pub const FUNCTIONS: u32 = 2048;
pub const TABLE: u64 = 2048;
pub const SEGMENTS: u32 = 256;
pub const PAGES: u64 = 128;
pub const RECURSION: usize = 128;
pub const STACK: usize = 512 * 1024;
pub const CALLBACK: u64 = 50_000_000;
pub const OPERATION: u64 = 300_000_000;
pub const CALLS: u32 = 256;
pub const RNG: u32 = 64;
pub const STATE: usize = 1024 * 1024;
// Reserve space for the envelope, resources, config and message alongside state.
pub const WIRE: usize = STATE + 512 * 1024;
pub const RESOURCE_BINDINGS: usize = 512 * 1024;
pub const RESOURCE_INPUT: usize = 128 * 1024;
pub const CONFIG: usize = 32 * 1024;
pub const PAYLOAD: usize = 32 * 1024;
pub const TEXT: usize = 16 * 1024;
pub const DEPTH: usize = 32;
pub const NODES: usize = 16384;
pub const ARRAY: usize = 4096;
pub const EFFECTS: usize = 64;
pub const NOTES: usize = 16;
pub const REASON: usize = 1024;
pub const INSTALLED: usize = 64;
pub const BODY: usize = 128 * 1024;
pub const LOCALS: u64 = 65536;

// Format 2 only. Format 1 limits and execution identity remain unchanged.
pub const RESOURCE_BYTES: usize = 8 * 1024 * 1024;
pub const CATALOG_BYTES: usize = 64 * 1024 * 1024;
