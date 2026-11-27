package dev.phenix.canvas;
import java.util.*;
import java.util.function.Predicate;

public final class InputBindingsTest {
    private static void eq(Object expected,Object actual){
        if(!Objects.equals(expected,actual))throw new AssertionError(expected+" != "+actual);
    }
    public static void main(String[] args){
        InputBindings router=new InputBindings();
        Set<String> tools=new HashSet<>(Arrays.asList("external.paint","external.sculpt","external.measure"));
        Predicate<String> gesture=tools::contains;
        Predicate<String> action="external.command"::equals;
        class Host implements InputBindings.Sink {
            String active="external.paint";
            List<String> calls=new ArrayList<>();
            public String activeTool(){return active;}
            public void select(String id){active=id;}
            public void action(String id,String payload){calls.add(id+":"+payload);}
        }
        Host host=new Host();
        router.set("a",new InputBindings.Binding(InputBindings.Mode.HOLD,"external.sculpt",null));
        router.set("b",new InputBindings.Binding(InputBindings.Mode.HOLD,"external.measure",null));
        eq("external.paint",router.resolve(host.active,gesture));
        router.update(Arrays.asList("b","a"),true,gesture,action,host);
        eq("external.measure",router.resolve(host.active,gesture));
        router.update(Arrays.asList("a"),true,gesture,action,host);
        eq("external.sculpt",router.resolve(host.active,gesture));
        router.resetSignals();
        eq("external.paint",router.resolve(host.active,gesture));
        router.set("a",new InputBindings.Binding(InputBindings.Mode.TOGGLE,"external.sculpt",null));
        router.update(Arrays.asList("a"),true,gesture,action,host);
        eq("external.sculpt",host.active);
        router.update(Arrays.asList("a"),true,gesture,action,host);
        eq("external.sculpt",host.active);
        router.update(Collections.emptyList(),true,gesture,action,host);
        router.update(Arrays.asList("a"),true,gesture,action,host);
        eq("external.paint",host.active);
        router.set("a",new InputBindings.Binding(InputBindings.Mode.ACTION,"external.command","{\"x\":3}"));
        router.resetSignals();
        router.update(Arrays.asList("a"),true,gesture,action,host);
        router.update(Arrays.asList("a"),true,gesture,action,host);
        eq(Arrays.asList("external.command:{\"x\":3}"),host.calls);
        router.resetSignals();
        router.update(Arrays.asList("a"),false,gesture,action,host);
        router.update(Arrays.asList("a"),true,gesture,action,host);
        eq(1,host.calls.size());
        router.set("b",new InputBindings.Binding(InputBindings.Mode.HOLD,"absent.plugin",null));
        router.update(Arrays.asList("b"),true,gesture,action,host);
        eq("external.paint",router.resolve(host.active,gesture));
        router.set("b",new InputBindings.Binding(InputBindings.Mode.DISABLED,null,null));
        eq("external.paint",router.resolve(host.active,gesture));
        System.out.println("Input binding routing passed");
    }
}
