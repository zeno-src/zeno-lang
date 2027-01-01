# Zeno, for Homebrew. This file is written by tools/package.sh when a
# version is released: change that, not this.
#
#     brew tap zeno-src/zeno-lang https://github.com/zeno-src/zeno-lang
#     brew install zeno-src/zeno-lang/zeno
class Zeno < Formula
  desc "Small, readable, statically typed language for firmware"
  homepage "https://zeno-lang.org"
  version "0.98.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.98.0/zeno-0.98.0-macos-arm64.tar.gz"
      sha256 "0558db237cd209001b33b1cb4d88696847eff8dabe18e33dcd37c4c059a147f6"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.98.0/zeno-0.98.0-macos-x86_64.tar.gz"
      sha256 "a890ae16e3e8222fcf1e809dc4bffa0da0709d2558840da86b7b7a6bf8177b29"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.98.0/zeno-0.98.0-linux-arm64.tar.gz"
      sha256 "c3d1bd06cbca49cdbab2f8d5de26ab88bdd7122218d6c2bc886a173353fc7ecf"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.98.0/zeno-0.98.0-linux-x86_64.tar.gz"
      sha256 "0caa4815b6db40ee16ecca5f48e425f8fb652fbf395391733f7d25975228bdfd"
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
