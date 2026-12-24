import QtQuick

// The test puts plugin/i18n/en.json in `table`. A name that is not in it
// comes back as it is, which a test then sees.
QtObject {
  property var directory
  property var table: ({})
  function t(name) { return table[name] || name }
}
