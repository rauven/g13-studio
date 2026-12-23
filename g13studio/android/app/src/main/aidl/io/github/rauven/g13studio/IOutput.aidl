package io.github.rauven.g13studio;

/** What the app asks of the process that Shizuku runs for it. */
interface IOutput {
    /** Shizuku calls this to end the process. */
    void destroy() = 16777114;
    void write(int device, in byte[] events) = 1;
    void close(int device) = 2;
    String apps() = 3;
    void launch(String target) = 4;
}
