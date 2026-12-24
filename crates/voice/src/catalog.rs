//! What is downloaded, pinned by size and hash.

/// The version of the engine, of its C interface and of the packages.
pub const VERSION: &str = "0.6.0";
/// Says which header the engine was built with, see `contract.json` in its package.
pub const HEADER: &str = "bbf5386cbd965136";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    Sha256(&'static str),
    Sha512(&'static str),
}

/// One file of the download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// The name within the folder.
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub hash: Hash,
}

/// An archive with the engine for one system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Engine {
    pub part: Part,
    /// The folder it is unpacked into.
    pub folder: &'static str,
    /// The library within that folder.
    pub library: &'static str,
    pub unpacked: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Catalog {
    pub engine: Engine,
    pub model: Part,
}

macro_rules! engine {
    ($system:literal, $library:literal, $bytes:literal, $unpacked:literal, $hash:literal) => {
        Engine {
            part: Part {
                file: concat!("engine-0.6.0-", $system, ".tgz"),
                url: concat!(
                    "https://registry.npmjs.org/@transcribe-cpp/",
                    $system,
                    "/-/",
                    $system,
                    "-0.6.0.tgz"
                ),
                bytes: $bytes,
                hash: Hash::Sha512($hash),
            },
            folder: concat!("engine-0.6.0-", $system),
            library: $library,
            unpacked: $unpacked,
        }
    };
}

const WINDOWS_X64: Engine = engine!(
    "win32-x64-cpu-vulkan",
    "transcribe.dll",
    18_226_725,
    56_755_889,
    "1bd7a6fda75923bcffbef61c535db9ddbdea7b641a5ef6ca0bdaaa242ac0b57305004b4063f3c545d03ae2322488c11359a990ebd1430e385ff5b7dbf5f439d6"
);
const MACOS_ARM64: Engine = engine!(
    "darwin-arm64-metal",
    "libtranscribe.dylib",
    2_907_098,
    9_876_338,
    "4f485711efe8b317ba595916184c3241b0af5b2efcac9aef11afa22aebcf95d4afb96a1c0456fdee47ecec107e87cf3c9122e8bcbf84956fe52ae0b95089ba53"
);
const MACOS_X64: Engine = engine!(
    "darwin-x64-cpu",
    "libtranscribe.dylib",
    1_948_842,
    4_292_118,
    "8affe818965b96569f57b3fd148eaad3a587940065f54b77075ab5faa18e2f2b5a0fa6d049d06a413cf1bf480386c1710e1ecf321e7e24be6928f447d2d3cce7"
);
const LINUX_X64: Engine = engine!(
    "linux-x64-cpu-vulkan",
    "libtranscribe.so",
    22_884_209,
    67_233_410,
    "7b6eb753e2c4bda84a412f74ec1fbf80aca62107f466797c573903d95a49964cd80a3d56e9d224cebeea65ca32fc498a826120da0d31a9aa536743abb9d21b50"
);
const LINUX_ARM64: Engine = engine!(
    "linux-arm64-cpu-vulkan",
    "libtranscribe.so",
    18_556_425,
    55_440_464,
    "7b97a7870bb327d11d3bd53f26b2c262e9d9f1c426d74eb9182a48da0e0b27acf3ee649d4df4947a00e92e5517f9270a6143ad8cd553db66e85a447c5ce21377"
);

const MODEL: Part = Part {
    file: "cohere-transcribe-2.0-Q8_0.gguf",
    url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/c5ee570b152bafdede71a08da15a10526d889209/cohere-transcribe-2.0-Q8_0.gguf",
    bytes: 2_352_361_856,
    hash: Hash::Sha256("5541edf296d1c2eac72aa299d653ad750dc1161c8986e1a3df560c3f1507d9ca"),
};

/// What this computer needs. `None` where there is no engine for it.
pub fn here() -> Option<Catalog> {
    let engine = if cfg!(all(windows, target_arch = "x86_64")) {
        WINDOWS_X64
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        MACOS_ARM64
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        MACOS_X64
    } else if cfg!(all(target_os = "linux", target_env = "gnu", target_arch = "x86_64")) {
        LINUX_X64
    } else if cfg!(all(target_os = "linux", target_env = "gnu", target_arch = "aarch64")) {
        LINUX_ARM64
    } else {
        return None;
    };
    Some(Catalog { engine, model: MODEL })
}

impl Catalog {
    /// All that goes over the network.
    pub fn bytes(&self) -> u64 {
        self.engine.part.bytes + self.model.bytes
    }
}

/// What the model understands: the code, and what a language calls itself.
pub const LANGUAGES: [(&str, &str); 14] = [
    ("ar", "العربية"),
    ("de", "Deutsch"),
    ("el", "Ελληνικά"),
    ("en", "English"),
    ("es", "Español"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("vi", "Tiếng Việt"),
    ("zh", "中文"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hash_is_whole() {
        for engine in [WINDOWS_X64, MACOS_ARM64, MACOS_X64, LINUX_X64, LINUX_ARM64] {
            let Hash::Sha512(hash) = engine.part.hash else { panic!("another hash") };
            assert_eq!(hash.len(), 128, "{}", engine.folder);
            assert!(engine.part.url.contains(VERSION) && engine.folder.contains(VERSION));
        }
        let Hash::Sha256(hash) = MODEL.hash else { panic!("another hash") };
        assert_eq!(hash.len(), 64);
    }
}
