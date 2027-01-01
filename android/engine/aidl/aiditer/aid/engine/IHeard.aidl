package aiditer.aid.engine;

/** What the engine tells while it writes. */
oneway interface IHeard {
    void heard(in byte[] thinking, in byte[] text);
}
