# Zeno, for Homebrew. This file is written by tools/package.sh when a
# version is released: change that, not this.
#
#     brew tap zeno-src/zeno-lang https://github.com/zeno-src/zeno-lang
#     brew install zeno-src/zeno-lang/zeno
class Zeno < Formula
  desc "Small, readable, statically typed language for firmware"
  homepage "https://zeno-lang.org"
  version "0.96.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.96.0/zeno-0.96.0-macos-arm64.tar.gz"
      sha256 "e0429a039480a501ad31437d3df5030bfeeaad419f6ae3892074c1f5231fe0b6"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.96.0/zeno-0.96.0-macos-x86_64.tar.gz"
      sha256 "f68f7a28aed2ccb87a82872241c71b77e40db848b3e9a6dbffb3824db5acea1c"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.96.0/zeno-0.96.0-linux-arm64.tar.gz"
      sha256 "5b17e7b1de24c6a4a0c50be8e0d659a6ad9333eb2a00311a8e45ddf622dfabf9"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.96.0/zeno-0.96.0-linux-x86_64.tar.gz"
      sha256 "4c884ef6f42b3dbad9a72abe383e95c1327bb6f8b0b8a2dd884ac8b98077d389"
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
