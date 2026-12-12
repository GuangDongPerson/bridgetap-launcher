import com.sun.tools.attach.VirtualMachine;

/** {@code java Attach.java <pid> <agent.jar> <agent args>} - run with JDK 9+. */
public final class Attach {
    public static void main(String[] args) throws Exception {
        VirtualMachine vm = VirtualMachine.attach(args[0]);
        try {
            vm.loadAgent(args[1], args.length > 2 ? args[2] : "");
            System.out.println("agent loaded into " + args[0]);
        } finally {
            vm.detach();
        }
    }
}
