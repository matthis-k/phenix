pragma Singleton
import QtQml
QtObject {
    function scope() {
        return { fn:function(name, callback){ return callback; } };
    }
}
