# Zeno, for Homebrew. This file is written by tools/package.sh when a
# version is released: change that, not this.
#
#     brew tap zeno-src/zeno-lang https://github.com/zeno-src/zeno-lang
#     brew install zeno-src/zeno-lang/zeno
class Zeno < Formula
  desc "Small, readable, statically typed language for firmware"
  homepage "https://zeno-lang.org"
  version "0.15.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.15.0/zeno-0.15.0-macos-arm64.tar.gz"
      sha256 "57915b28aafdc167b9b596b258d3fd91895b6191e0730378c7860c7258368673"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.15.0/zeno-0.15.0-macos-x86_64.tar.gz"
      sha256 "172d9634eba6df5c20cd5b45e8573b0bb2d96a52eb4be9b38cf85e246c62d05c"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.15.0/zeno-0.15.0-linux-arm64.tar.gz"
      sha256 "dde0b5cfd5e9a36ee3790b25e3cb5ddae8b641bae80d65a0756f7f352cd846b1"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.15.0/zeno-0.15.0-linux-x86_64.tar.gz"
      sha256 "972d19fac127e6a892a1abc60f2c0c9b0f4f636387fdcf845f9e2517a09819aa"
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
