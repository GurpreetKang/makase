pragma Singleton
import QtQuick

QtObject {
  property var menu: ({ background: "#000", text: "#fff", border: "#888", scrim: "#000" })
  property color warning: "orange"
  property color accent: "blue"
  property color urgent: "red"
}
