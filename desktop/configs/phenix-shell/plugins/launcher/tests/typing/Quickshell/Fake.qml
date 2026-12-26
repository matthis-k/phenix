pragma Singleton
import QtQml
QtObject {
    function execDetached(obj) { throw new Error("Unexpected activation") }
}
