# Zeno, for Homebrew. This file is written by tools/package.sh when a
# version is released: change that, not this.
#
#     brew tap zeno-src/zeno-lang https://github.com/zeno-src/zeno-lang
#     brew install zeno-src/zeno-lang/zeno
class Zeno < Formula
  desc "Small, readable, statically typed language for firmware"
  homepage "https://zeno-lang.org"
  version "0.9.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.9.0/zeno-0.9.0-macos-arm64.tar.gz"
      sha256 "bfdb89457e1e6946ab79b6b0696454a960b89651fe96bbcb57083774e43e11ea"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.9.0/zeno-0.9.0-macos-x86_64.tar.gz"
      sha256 "bd0f31a5d926ebfe2a1032efbf8ab6f4c77733fc203fa2f6a9bd31bc86e80e23"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.9.0/zeno-0.9.0-linux-arm64.tar.gz"
      sha256 "33d67a30a6ced5ccee5a5bb5b17a3571289aa8aaec4ec02f03f221f6573f6007"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.9.0/zeno-0.9.0-linux-x86_64.tar.gz"
      sha256 "998bab6cdfafd135d4f970e6a38685b2bb82b3462714e7edda58cd0a47f021ce"
    end
  end

  def install
    bin.install "zeno"
    # Zeno built for a browser, which `zeno build --web` looks for
    # beside `zeno`.
    bin.install "zeno.wasm" if File.exist?("zeno.wasm")
    doc.install "README.md", "docs"
    pkgshare.install "examples", "editors"
  end

  def caveats
    <<~EOS
      `zeno build` hands the C it writes to a C compiler, and `zeno fetch`
      gets packages with git. On macOS both come with Apple's command
      line tools: xcode-select --install
      The examples are in #{opt_pkgshare}/examples
    EOS
  end

  test do
    assert_equal "zeno #{version}", shell_output("#{bin}/zeno --version").strip
    assert_equal "Hello, Zeno!", shell_output("#{bin}/zeno run #{pkgshare}/examples/hello.zeno").strip
  end
end
