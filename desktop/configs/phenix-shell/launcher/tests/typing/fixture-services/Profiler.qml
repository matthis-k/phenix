pragma Singleton
import QtQml
QtObject {
    function scope() { return {fn: function(name, f) { return f; }, begin: function(){}, end: function(){}, mark: function(){} } }
}
