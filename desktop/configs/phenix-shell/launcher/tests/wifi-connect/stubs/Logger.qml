pragma Singleton
import QtQml
QtObject {
    function scope() {
        return { trace:function(){}, debug:function(){}, info:function(){},
            warn:function(){}, error:function(){} };
    }
}
