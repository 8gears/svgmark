# Template: packaging/release.py formula fills the @...@ placeholders from a release's
# SHA256SUMS and the workflow pushes the result to 8gears/homebrew-tap.
#
# The URLs are OCI blobs. The registry serves blobs of a public project to anyone, but only
# if some Authorization header is present; "QQ==" is what Homebrew itself sends to ghcr.io.
class Svgmark < Formula
  desc "Turn ASCII diagrams into SVG, with color tags and hand-drawn rendering"
  homepage "https://github.com/8gears/svgmark"
  version "@VERSION@"
  # The binary embeds Excalifont, licensed OFL-1.1; its licence ships next to it.
  license all_of: ["Apache-2.0", "OFL-1.1"]

  on_macos do
    on_arm do
      url "@URL_aarch64-apple-darwin@", header: "Authorization: Bearer QQ=="
      sha256 "@SHA256_aarch64-apple-darwin@"
    end
    on_intel do
      url "@URL_x86_64-apple-darwin@", header: "Authorization: Bearer QQ=="
      sha256 "@SHA256_x86_64-apple-darwin@"
    end
  end

  on_linux do
    on_arm do
      url "@URL_aarch64-unknown-linux-musl@", header: "Authorization: Bearer QQ=="
      sha256 "@SHA256_aarch64-unknown-linux-musl@"
    end
    on_intel do
      url "@URL_x86_64-unknown-linux-musl@", header: "Authorization: Bearer QQ=="
      sha256 "@SHA256_x86_64-unknown-linux-musl@"
    end
  end

  def install
    bin.install "svgmark"
    prefix.install "Excalifont-LICENSE.txt"
  end

  test do
    (testpath/"box.bob").write "+---+\n| a |\n+---+\n"
    assert_match "<svg", shell_output("#{bin}/svgmark #{testpath}/box.bob")
    assert_match version.to_s, shell_output("#{bin}/svgmark --version")
    system bin/"svgmark", testpath/"box.bob", "-o", testpath/"box.png"
    assert_equal "\x89PNG".b, (testpath/"box.png").binread(4)
  end
end
