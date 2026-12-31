//! The engines besides Ollama. They use the models Ollama looks after, so they can only be added to it.

/// One file of an official release. The helper refuses every other file.
pub struct File {
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extra {
    LlamaCpp,
    KoboldCpp,
}

/// The CUDA 12 build, because CUDA 13 needs a first start of some minutes on some cards. The second archive holds
/// NVIDIA's libraries for it. Fingerprints: the release's page on GitHub, `digest` of each file.
const LLAMA_CPP: [File; 3] = [
    File {
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-ubuntu-cuda-12.8-x64.tar.gz",
        size: 242_645_820,
        sha256: "ded84158a9ea5af84349398dee449a17ab266584a2aa77ddfd1cf8dd7729cf82",
    },
    File {
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13368/cudart-llama-b13368-bin-ubuntu-cuda-12.8-x64.tar.gz",
        size: 594_379_620,
        sha256: "c9bd3c9415eecbd5295e160845264d153e6715977be83b3469130d2900f5bc22",
    },
    // OpenSSL 3, which llama.cpp was built with and doesn't start without. Fedora 45 no longer has it. From Ubuntu's own
    // archive; the fingerprint is in its list of packages for "noble-updates". It is never used for a connection,
    // because there is no network.
    File {
        url: "https://launchpad.net/ubuntu/+archive/primary/+files/libssl3t64_3.0.13-0ubuntu3.18_amd64.deb",
        size: 1_944_668,
        sha256: "c2c941886904b537c1ce781eb0f6a4ff212c57daa699a1c721863693422049b9",
    },
];
const KOBOLD_CPP: [File; 1] = [File {
    url: "https://github.com/LostRuins/koboldcpp/releases/download/v1.127.1/koboldcpp-linux-x64",
    size: 702_121_640,
    sha256: "807e11312c58221bdd318ae90edf78476c791f0e95d7703759bae403adf0bf08",
}];

impl Extra {
    pub const ALL: [Extra; 2] = [Extra::LlamaCpp, Extra::KoboldCpp];

    /// Its name in actions, folders, service files and socket files.
    pub fn id(self) -> &'static str {
        match self {
            Extra::LlamaCpp => "llama-cpp",
            Extra::KoboldCpp => "koboldcpp",
        }
    }

    pub fn find(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.id() == id)
    }

    /// The version AIDirectio is tested with. To change it, change the files above too and run `tests/vm/run.sh`.
    pub fn version(self) -> &'static str {
        match self {
            Extra::LlamaCpp => "1.2.0 (b13368)",
            Extra::KoboldCpp => "1.127.1",
        }
    }

    /// What the program itself says when asked for its version.
    pub(crate) fn says(self) -> &'static str {
        match self {
            Extra::LlamaCpp => "build 13368",
            Extra::KoboldCpp => "1.127.1",
        }
    }

    pub fn files(self) -> &'static [File] {
        match self {
            Extra::LlamaCpp => &LLAMA_CPP,
            Extra::KoboldCpp => &KOBOLD_CPP,
        }
    }

    pub fn size(self) -> u64 {
        self.files().iter().map(|file| file.size).sum()
    }

    /// Room for unpacking, besides the download itself. KoboldCpp unpacks itself twice on the way.
    pub(crate) fn room(self) -> u64 {
        match self {
            Extra::LlamaCpp => 1_500_000_000,
            Extra::KoboldCpp => 3_000_000_000,
        }
    }

    pub(crate) fn service(self) -> String {
        format!("aidirectio-{}.service", self.id())
    }

    pub(crate) fn socket(self) -> String {
        format!("aidirectio-{}.socket", self.id())
    }
}
