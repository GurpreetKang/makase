pragma Singleton
import QtQuick

QtObject {
  property var font: ({ family: "", heading: 18, body: 14 })
  property var spacing: ({ md: 8, panelPadding: 8 })
  property int gapsOut: 4
  property int cornerRadius: 0
  function space(n) { return n }
}
