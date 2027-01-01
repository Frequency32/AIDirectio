package aiditer.aid.engine;

import aiditer.aid.engine.IHeard;
import android.os.ParcelFileDescriptor;

/** The engine in its closed-off process. load and ask take long, so never call them on the main thread. */
interface IEngine {
    /** `kind` is the processor the library is for. Gives back an empty text, or a word for what went wrong. */
    String load(String kind, in ParcelFileDescriptor model, int words, int threads, int threadsToRead, boolean repack);
    boolean thinks();
    String ask(in int[] roles, in List<String> texts, boolean think, int most, float heat, IHeard heard);
    float[] measure(int threads, int read, int write);
    oneway void halt();
    /** Memory in use, in kB: all of it, and the part that Android can't simply drop. */
    long[] memory();
    /** What this process can reach, for the test app and our own tests. */
    List<String> reach(String file);
}
