// Read-only: for every BFApp::loadString call, where the destination buffer is and how many bytes it has.
// Buffers passed in by a caller are followed into that caller. Arg: output file.
//
// STACK room is the distance to the next stack symbol above the buffer (or to the return address), so it is an
// upper bound: saved registers count towards the topmost local, and a buffer the decompiler splits reads short.
// @category OpenZT

import java.io.PrintWriter;
import java.util.*;

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.Data;
import ghidra.program.model.listing.Function;
import ghidra.program.model.pcode.*;
import ghidra.program.model.symbol.Reference;

public class FindLoadStringBuffers extends GhidraScript {
    private DecompInterface decompiler;
    private final Deque<long[]> work = new ArrayDeque<>();
    private final Set<String> seen = new HashSet<>();
    private PrintWriter out;

    @Override
    public void run() throws Exception {
        out = new PrintWriter(getScriptArgs()[0], "UTF-8");
        decompiler = new DecompInterface();
        decompiler.openProgram(currentProgram);
        addSink(0x00404e0aL, 3);
        while (!work.isEmpty() && !monitor.isCancelled()) {
            long[] item = work.poll();
            trace(toAddr(item[0]), (int) item[1]);
        }
        decompiler.dispose();
        out.close();
    }

    private void addSink(long entry, int input) {
        if (seen.add(entry + " " + input)) work.add(new long[] {entry, input});
    }

    private void trace(Address sink, int input) {
        Function target = getFunctionAt(sink);
        out.println("== SINK " + (target == null ? sink : target.getName(true)) + "@" + sink + " input " + input);
        Set<Function> callers = new LinkedHashSet<>();
        for (Reference ref : getReferencesTo(sink)) {
            Function f = getFunctionContaining(ref.getFromAddress());
            if (ref.getReferenceType().isData()) {
                out.println("DATA\t" + ref.getFromAddress() + "\t" + (f == null ? "" : f.getName(true)));
            } else if (f == null) {
                out.println("NOFUNC\t" + ref.getFromAddress());
            } else {
                callers.add(f);
            }
        }
        for (Function f : callers) {
            DecompileResults result = decompiler.decompileFunction(f, 120, monitor);
            HighFunction hf = result.getHighFunction();
            if (hf == null) {
                out.println("FAILED\t" + f.getEntryPoint() + "\t" + f.getName(true));
                continue;
            }
            boolean found = false;
            Iterator<PcodeOpAST> ops = hf.getPcodeOps();
            while (ops.hasNext()) {
                PcodeOpAST op = ops.next();
                if (op.getOpcode() != PcodeOp.CALL || !op.getInput(0).getAddress().equals(sink)) continue;
                found = true;
                String site = op.getSeqnum().getTarget() + "\t" + f.getName(true) + "@" + f.getEntryPoint();
                if (input >= op.getNumInputs()) {
                    out.println("MISSING\t" + site);
                    continue;
                }
                report(site, f, hf, op.getInput(input));
            }
            if (!found) out.println("NOCALL\t" + f.getEntryPoint() + "\t" + f.getName(true));
        }
    }

    private void report(String site, Function f, HighFunction hf, Varnode v) {
        long extra = 0;
        for (int depth = 0; depth < 10; depth++) {
            HighVariable hv = v.getHigh();
            PcodeOp def = v.getDef();
            if (def == null) {
                if (hv instanceof HighParam) {
                    int slot = ((HighParam) hv).getSlot();
                    out.println("PARAM\t" + site + "\tslot " + slot + " +" + extra);
                    addSink(f.getEntryPoint().getOffset(), slot + 1);
                } else if (v.isConstant() || v.isAddress()) {
                    global(site, v.getOffset() + extra);
                } else {
                    out.println("OTHER\t" + site + "\t" + v);
                }
                return;
            }
            int opcode = def.getOpcode();
            if (opcode == PcodeOp.COPY || opcode == PcodeOp.CAST || opcode == PcodeOp.INDIRECT) {
                if (opcode == PcodeOp.INDIRECT && def.getInput(0).isConstant()) {
                    out.println("OTHER\t" + site + "\tcreated by a call, " + v);
                    return;
                }
                v = def.getInput(0);
            } else if (opcode == PcodeOp.MULTIEQUAL) {
                for (Varnode in : def.getInputs()) {
                    if (in.getDef() == null || in.getDef().getOpcode() != PcodeOp.MULTIEQUAL) report(site, f, hf, in);
                }
                return;
            } else if (opcode == PcodeOp.PTRSUB || opcode == PcodeOp.INT_ADD || opcode == PcodeOp.PTRADD) {
                Varnode base = def.getInput(0);
                Varnode offset = def.getInput(1);
                if (!offset.isConstant()) {
                    out.println("OTHER\t" + site + "\t" + def.getMnemonic() + " non-constant offset");
                    return;
                }
                long value = (int) offset.getOffset();
                if (opcode == PcodeOp.PTRADD) value *= (int) def.getInput(2).getOffset();
                if (base.isRegister() && base.getDef() == null && currentProgram.getRegister(base.getAddress(), 4) != null
                        && currentProgram.getRegister(base.getAddress(), 4).getName().equals("ESP")) {
                    stack(site, hf, value + extra);
                    return;
                }
                if (base.isConstant() && base.getOffset() == 0) {
                    global(site, value + extra);
                    return;
                }
                extra += value;
                v = base;
            } else if (opcode == PcodeOp.CALL) {
                Function callee = getFunctionAt(def.getInput(0).getAddress());
                out.println("OTHER\t" + site + "\tresult of " + (callee == null ? def.getInput(0) : callee.getName(true)) + " +" + extra);
                return;
            } else {
                out.println("OTHER\t" + site + "\t" + def.getMnemonic() + " +" + extra);
                return;
            }
        }
        out.println("OTHER\t" + site + "\ttoo deep");
    }

    private void stack(String site, HighFunction hf, long offset) {
        long next = 0;
        String type = "?";
        int size = -1;
        Iterator<HighSymbol> symbols = hf.getLocalSymbolMap().getSymbols();
        while (symbols.hasNext()) {
            HighSymbol s = symbols.next();
            if (s.getStorage() == null || !s.getStorage().isStackStorage()) continue;
            long at = s.getStorage().getStackOffset();
            if (at == offset) {
                type = s.getDataType().getName();
                size = s.getSize();
            } else if (at > offset && at < next) {
                next = at;
            }
        }
        out.println("STACK\t" + site + "\toffset " + offset + "\troom " + (next - offset) + "\t" + type + " (" + size + ")");
    }

    private void global(String site, long address) {
        Address a = toAddr(address & 0xffffffffL);
        Data data = currentProgram.getListing().getDataContaining(a);
        Address next = null;
        for (Address r : currentProgram.getReferenceManager().getReferenceDestinationIterator(a.add(1), true)) {
            next = r;
            break;
        }
        out.println("GLOBAL\t" + site + "\t" + a + "\troom " + (next == null ? -1 : next.subtract(a))
                + "\t" + (data == null ? "undefined" : data.getDataType().getName() + " (" + data.getLength() + ")"));
    }
}
