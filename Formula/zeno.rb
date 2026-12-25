# Zeno, for Homebrew. This file is written by tools/package.sh when a
# version is released: change that, not this.
#
#     brew tap zeno-src/zeno-lang https://github.com/zeno-src/zeno-lang
#     brew install zeno-src/zeno-lang/zeno
class Zeno < Formula
  desc "Small, readable, statically typed language for firmware"
  homepage "https://zeno-lang.org"
  version "0.95.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.95.0/zeno-0.95.0-macos-arm64.tar.gz"
      sha256 "6db2b56e8d7fcab774d8512e954c7aad7435d9c6bcdad6de04fde58b10a3088b"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.95.0/zeno-0.95.0-macos-x86_64.tar.gz"
      sha256 "ea30d41fdb6968cd9049316ee1475af93b8801e209cda29ec82d15e5322afd7b"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.95.0/zeno-0.95.0-linux-arm64.tar.gz"
      sha256 "3296f5947edb7acb7c74e0f5b4814d031c4ac3188fb52c95bb66fa539028065a"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.95.0/zeno-0.95.0-linux-x86_64.tar.gz"
      sha256 "a8f5d7d55a7a57d63b55eb26bae00679931e0cb0372eee6aa9f28f4d27e02512"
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
