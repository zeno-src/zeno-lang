# Zeno, for Homebrew. This file is written by tools/package.sh when a
# version is released: change that, not this.
#
#     brew tap zeno-src/zeno-lang https://github.com/zeno-src/zeno-lang
#     brew install zeno-src/zeno-lang/zeno
class Zeno < Formula
  desc "Small, readable, statically typed language for firmware"
  homepage "https://zeno-lang.org"
  version "0.102.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.102.0/zeno-0.102.0-macos-arm64.tar.gz"
      sha256 "915e9a0c5a12bdb7fd1b409079768c1331ceb03251f50d82c4b5e3dd260abc19"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.102.0/zeno-0.102.0-macos-x86_64.tar.gz"
      sha256 "c8e7a9c9092b5e161c6a627cbd26a6ff8d286e6940e4937ff38c5f820e5ad7d5"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.102.0/zeno-0.102.0-linux-arm64.tar.gz"
      sha256 "ecb9e57269d5f1038e2af21bb274ae4bbaad248a86294c2342ee08ebc8b95e56"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.102.0/zeno-0.102.0-linux-x86_64.tar.gz"
      sha256 "ccc3bbb95e0d2be472e60e810b25e9cc8db4f0f327961a037218b0ec135257a1"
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
