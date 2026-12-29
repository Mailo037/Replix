/**
 * What the page is in the middle of. Closed to the tray, Moki's window goes after a while,
 * and the page with it (see `shell.rs`); not while something here would be cut short.
 */
class Work {
  private running = $state(0);
  /** A new hotkey is being picked and Moki's own are let go; only the page takes them back. */
  hotkeysPaused = $state(false);
  busy = $derived(this.running > 0 || this.hotkeysPaused);

  /** Counts a task until it is done, one way or the other. */
  during<T>(task: Promise<T>): Promise<T> {
    this.running++;
    const done = () => void this.running--;
    task.then(done, done);
    return task;
  }
}

export const work = new Work();
