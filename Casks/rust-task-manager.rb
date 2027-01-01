cask "rust-task-manager" do
  version "0.1.2"
  sha256 "1c30b4a3e06ca99059e0152f7fc3392c55cf5b670c5f39ea741342454989aa68"

  url "https://github.com/SpaceCorps/rust-task-manager/releases/download/v#{version}/RustTaskManager-macos.dmg"
  name "Rust Task Manager"
  desc "Task manager with history, ports and a process tree"
  homepage "https://github.com/SpaceCorps/rust-task-manager"

  app "RustTaskManager.app"
  binary "#{appdir}/RustTaskManager.app/Contents/MacOS/rtm"

  zap trash: "~/Library/Application Support/RustTaskManager"
end
