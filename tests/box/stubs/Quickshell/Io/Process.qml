import QtQuick

// Records what the box starts and writes. The test plays the binary's part.
QtObject {
  property var command: []
  property bool running: false
  property bool stdinEnabled: false
  property var stdout: null
  property var runs: []
  property var sent: []
  signal started()
  signal exited(int exitCode, int exitStatus)
  function write(text) { sent = sent.concat([text]) }
  onRunningChanged: if (running) {
    runs = runs.concat([command.slice(1).join(" ")])
    started()
  }
}
