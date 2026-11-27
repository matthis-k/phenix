package dev.phenix.canvas;

import java.util.*;
import java.util.function.Predicate;

/** Platform-independent routing of normalized input signals. Nothing here
 * knows a physical button, tool ID, plugin, document, or Android class. */
final class InputBindings {
    enum Mode { DISABLED, HOLD, TOGGLE, ACTION }
    static final class Binding {
        final Mode mode;
        final String target;
        final String input;
        Binding(Mode mode,String target,String input){
            this.mode=Objects.requireNonNull(mode);this.target=target;this.input=input;
        }
    }
    interface Sink {
        String activeTool();
        void select(String target);
        void action(String target,String input);
    }
    private final Map<String,Binding> bindings=new LinkedHashMap<>();
    private final Set<String> pressed=new LinkedHashSet<>();
    private final Map<String,String> toggleReturn=new HashMap<>();
    void set(String source,Binding binding){
        bindings.put(source,binding);toggleReturn.remove(source);
    }
    Binding get(String source){
        Binding b=bindings.get(source);return b==null?new Binding(Mode.DISABLED,null,null):b;
    }
    void resetSignals(){pressed.clear();}
    /**
     * Edges are consumed once even while a stroke is in flight. Such a
     * stroke cannot be interrupted by toggle or command dispatch.
     */
    void update(Collection<String> active,boolean allowEdges,Predicate<String> isGesture,Predicate<String> isAction,Sink sink){
        Set<String> prior=new HashSet<>(pressed);
        pressed.clear();pressed.addAll(active);
        if(!allowEdges)return;
        for(String source:pressed){
            if(prior.contains(source))continue;
            Binding b=get(source);
            if(b.target==null)continue;
            if(b.mode==Mode.TOGGLE&&isGesture.test(b.target)){
                String current=sink.activeTool();
                String previous=toggleReturn.remove(source);
                if(Objects.equals(current,b.target)){
                    if(previous!=null&&isGesture.test(previous))sink.select(previous);
                }else{
                    if(current!=null&&isGesture.test(current))toggleReturn.put(source,current);
                    sink.select(b.target);
                }
            }else if(b.mode==Mode.ACTION&&isAction.test(b.target)){
                sink.action(b.target,b.input==null?"null":b.input);
            }
        }
    }
    /** The caller latches this result for an entire pointer gesture.
     * Ordered active signals express input precedence, not tool semantics. */
    String resolve(String fallback,Predicate<String> isGesture){
        for(String source:pressed){
            Binding b=get(source);
            if(b.mode==Mode.HOLD&&b.target!=null&&isGesture.test(b.target))return b.target;
        }
        return fallback;
    }
}
