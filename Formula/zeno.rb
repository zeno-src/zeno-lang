# Zeno, for Homebrew. This file is written by tools/package.sh when a
# version is released: change that, not this.
#
#     brew tap zeno-src/zeno-lang https://github.com/zeno-src/zeno-lang
#     brew install zeno-src/zeno-lang/zeno
class Zeno < Formula
  desc "Small, readable, statically typed language for firmware"
  homepage "https://zeno-lang.org"
  version "0.29.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.29.0/zeno-0.29.0-macos-arm64.tar.gz"
      sha256 "f09f9860d5f772f617ce69ae68ce36572908e6f270e7b89c6c8c65ddd7b7777d"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.29.0/zeno-0.29.0-macos-x86_64.tar.gz"
      sha256 "722f382ea05fd74f84fde91f07437c8251b4f85fbe1d0985e3283383e8fcfb09"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.29.0/zeno-0.29.0-linux-arm64.tar.gz"
      sha256 "334c9f73bf8796daa0970ca0a5e4e2351c72e35307240b51b243c13c7bc3aff0"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.29.0/zeno-0.29.0-linux-x86_64.tar.gz"
      sha256 "dc988ed044e16cc1175d306328d4b14f4cc59e894e13ca786cd01a93143e2ce7"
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
