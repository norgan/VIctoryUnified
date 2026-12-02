# PC-native memory (experimental)

The console has one memory that the CPU and the GPU both read and write. VIctoryUnified keeps the game's address space exactly as the game expects. Each title buffer the card uses gets a **host copy**:
- what the game's CPU writes goes **up** to it before a submission (a *refresh*);
- what shaders write comes **back** into game memory after it (a *landing*).

The goal is a memory that keeps each resource where its user is: GPU-only data stays in VRAM, CPU-only data goes straight to where the card reads it, and nothing moves that nobody reads. It's built in steps behind `VICTORY_PC_MEMORY=1`. Without it everything runs as before.

## What already exists (reused, not duplicated)

| Asked for | Already in the runtime |
| --- | --- |
| Dirty-range tracking | Per 4 KiB page through the kernel's write watch on title memory (`watch.rs`); read-only guards with a fault handler on views of physical pages; a journal so overlapping copies share answers |
| Incremental sync | A refresh copies only pages written since the last one, and of them only the words that changed (`shadow.rs` `copy_stale`, `changed_runs`) |
| GPU resources in VRAM | Host copies of big buffers live in card memory (`VICTORY_CARD_BUFFERS_MB`) with a CPU-side twin; only changed words are sent up |
| Direct VRAM writes (Resizable BAR) | Windows outside buffers in a `D3D12_HEAP_TYPE_GPU_UPLOAD` heap (`VICTORY_WINDOWS_BAR_MB`) |
| No copy at all | Title memory opened as a card heap in place (`inplace.rs`) |
| Correct ordering | Each submission's bytes taken into memory of its own (`VICTORY_SEND_OWN`); card-side steps in flight order (`VICTORY_CARD_STEPS`) |
| Demand-driven read-back | Card copies are compared on the card and only changed pieces are fetched (`VICTORY_CARD_REHASH_RUNS`); landings merge only changed dwords, on 4 threads (`land.rs`) |
| Async transfers, fences | A relay thread lands flights beside the submitting thread; fences per flight |
| Residency | Budget checks before card copies; textures by level (`tiles.rs`); a texture pool |

## Where the frame goes (RTX 4060, open world, 0.5 scale, DLSS Performance, FG 2x)

A frame of 53 ms (18.8 fps):

- **The submission-preparing thread worked 52.5 ms**: it's the limit. The game's threads waited 7 to 8 ms a frame at presents for it.
- Memory work on that thread, per frame:
  - refreshes: 11.8 ms, 49.7 MB in about 17,500 ranges;
  - asking the write watch: 3.5 ms, over 937 MB of address space;
  - taking each submission's own bytes: 2.0 ms.
- Descriptor heap mirroring on that thread: 12.9 ms.
- Landing, on the relay thread: about 10 ms a frame, 14 MB landed, 22.6 MB fetched from the card. It runs off the critical path, but makes the card compare 12,000 pieces a frame.
- The card was about 85% busy.

## Steps

1. **Ownership census** (`VICTORY_PC_MEMORY=1`, done). Each host copy records whether the CPU wrote it (a refresh after its first found changed bytes) and whether the GPU did (declared shader writes, or bytes landed). A log line with the frame rate gives:
   - copies and bytes that are CPU-only, GPU-only, both or neither;
   - the refreshed bytes going into CPU-only copies and into shared ones;
   - **the landed bytes coming from GPU-only copies**: what demand-driven read-backs could leave on the card.

   Nothing is skipped in this step.

   **Census result** (RTX 4060, about 5 minutes of open world, 79 frame lines, FG off, thin lists on):

   | | Steady (walking, ~45 ms frames) | Moving / streaming (60–79 ms frames) |
   | --- | --- | --- |
   | Submission-preparing thread | 37–43 ms | 50–60 ms |
   | Card busy | 87–98% | 49–77% |
   | Refreshes | 7.5–9 ms, 40–48 MB | 15–26 ms, 62–90 MB |
   | of them into CPU-only copies | 9.6–11 MB | 29–48 MB |
   | of them into shared copies | 26–32 MB | 27–31 MB |
   | Landed from GPU-only copies | 0.1 MB | 0.3 MB |
   | Landed from shared copies | 10.4–11.6 MB | 5–7 MB |
   | Ranges sent up to card copies | 27,000–50,000 | 9,000–30,000 |
   | Pieces compared on the card (changed) | about 12,000 (about 4%) | about 13,000 (about 4%) |

   Copies by owner at the end: 890 CPU-only (2.8 GB of title memory), 98 GPU-only (74 MB), 2,700 shared (584 MB).

   - **Landing from GPU-only copies is about 0.1 to 0.3 MB a frame.** Demand-driven read-back of them (the step 2 first planned) would save almost nothing, so it is dropped.
   - **The worst frames are the moving ones.** Their extra refresh volume is mostly CPU-only copies: 29 to 48 MB a frame of data the game's CPU writes and shaders only read.
   - **In steady play the card, not the CPU, is the tighter limit** (87–98% busy). Each frame it also runs our sends: tens of thousands of small copies and scatters into card copies.
   - **All landing, and the card-side compares, belong to shared copies.** Splitting them needs page-level ownership.

2. **CPU-only title buffers in CPU-written VRAM** (`VICTORY_PC_MEMORY=1`, implemented; `VICTORY_PC_MEMORY_BAR_MB`, 1024 by default, caps it and `0` turns it off).
   - **Which buffers.** A title buffer the game created without unordered access can't be written by shaders, so it's CPU-only from the start. No waiting for the census to learn it, and no migration later.
   - **What changes.** Today the copy of such a buffer, when it doesn't get a two-sided card copy (smaller than `VICTORY_CARD_BUFFERS_MIN_KB`, or card copies at `VICTORY_CARD_BUFFERS_MB`), is one buffer in system RAM that the card reads over PCIe at every use. With step 2 that one buffer is a `D3D12_HEAP_TYPE_GPU_UPLOAD` (Resizable BAR) buffer in VRAM. The CPU's refresh writes it exactly as it wrote the system-RAM buffer (`Shadow::copy`: whole dirty pages, written only, never read back), and shaders read it at VRAM speed.
   - **Why it's safe.** The bytes, and the moments they're written, are the same as before. Only where they live changes. That's the rule the existing `VICTORY_WINDOWS_BAR_MB` path for windows outside buffers already rests on (36 → 32 ms a frame there).
   - **What doesn't change:**
     - buffers shaders can write;
     - two-sided card copies (their per-submission sends keep the title's own copy commands in order);
     - in-place memory.
   - **Budget.** As card copies: only while a fifth of the card's budget stays free, and within `VICTORY_PC_MEMORY_BAR_MB`. Otherwise system RAM as before.
   - **Log line.** It gives the copies, their MB, the MB refreshed into them a frame, and the buffers turned down. It also gives the MB landed from them, which should be 0: a landing would read VRAM back over the bus (correct, but slow).
   - **Not done in this step.** CPU-only buffers that already have a two-sided card copy (big ones) keep their twin and sends: moving them off `VICTORY_SEND_OWN` needs the title's copy commands into them found first.
3. **Page-level ownership in shared copies.** 64 KiB blocks inside the 2,700 shared copies are marked by who writes them. That narrows the card-side compares (about 96% of compared pieces are unchanged) and the landing to blocks shaders actually wrote. It also finds round trips, where bytes a shader wrote in one copy are landed and refreshed into another copy of the same memory.
   **Test result (RTX 4060, 2026-11-29): step 2 placed 0 copies and turned down 0.** With `VICTORY_CARD_BUFFERS_MIN_KB=64` every title buffer gets a two-sided card copy: a copy's size is rounded up to 64 KiB, so even the smallest qualifies, and the card budget was never short. The one-sided copies left are windows outside buffers, which `VICTORY_WINDOWS_BAR_MB` already puts in BAR memory. Frame times matched the step 1 run (median 18.9 against 19.9 fps, different scenes). Step 2 stays: it takes effect where card copies are refused, as on cards with less VRAM.

   **Step 2b (implemented; `VICTORY_PC_MEMORY_BAR_FIRST`, on with PC-native memory, `0` for step 2 alone).** The CPU-only data is in two-sided card copies: about 2.4–2.8 GB, with a system-RAM twin and per-submission sends. Those sends exist for one hazard: the game's own buffer copies, which we execute on the CPU while preparing a submission, can write a buffer that submissions still in flight read. 2b:
   - **Marks.** Every title buffer copy, as it's recorded (`HostList::defer_copy`, and the copies done on the card, `place.rs`), marks the 64 KiB blocks it writes: one atomic OR per block, in a 2 MiB bitmap of title memory.
   - **Placement.** A buffer shaders can't write, whose memory no title copy has marked, gets a one-sided BAR copy at its first use, before a card copy is looked for. That means no system-RAM twin, no sends and no card steps for it. A buffer filled by a copy before its first use (an upload, then draws: the usual way) is marked by then and keeps its two-sided copy.
   - **Accounting.** A title copy into a 2b copy afterwards is the hazard. That copy then behaves as every one-sided copy does today (the existing rule, `shadow::card_all`). Its bytes are counted in the step 2b line ("copied into them ... after placement"). If the count isn't 0, the next step waits there for the flights that read the buffer.
   - **Unchanged.** Same budget as step 2 (`VICTORY_PC_MEMORY_BAR_MB`, a fifth of the card's budget free). Copies placed by 2b leave room for more card copies within `VICTORY_CARD_BUFFERS_MB`.

   **Test result (RTX 4060, 2026-11-29, one session against the step 2 session before it, different scenes):**
   - **Placement.** 2b placed about 2,020 buffers, 128 MB, all small ones, with 1.5 MB a frame of refresh going straight to VRAM. Landed from them: 0. 404 buffers (25 MB) were turned down by the 80% VRAM rule; the card is nearly full.
   - **Sends.** Ranges sent to card copies fell from 33,600 to 24,200 a frame (−28%), and the submissions' own bytes from 25.4 MB (2.17 ms) to 21.6 MB (1.84 ms).
   - **Frame time.** The average went from 57.7 to 54.3 ms (17.3 → 18.4 fps) and the 25th percentile from 47.0 to 43.6 ms. The median didn't move (52 to 53 ms), and the card stayed at 79% busy. The send reduction is clearly from 2b; the frame-time gain is within what different scenes give.
   - **Hazard.** Title copies into 2b copies after placement came to 5 to 23 KB a frame. Small, but not 0.
   - **The bulk didn't move.** About 2.3 GB of CPU-only data stayed in two-sided card copies. Those buffers are filled by the game's own copies (uploads), so 2b's marks exclude them.

   **2b hazard, fixed (2026-11-29).** Title copies into a one-sided BAR copy are done on the card at their place in the list, whatever their length (`place.rs`; the 8 MiB streaming limit no longer sends them to the CPU). A copy done on the CPU into such a copy makes its submission settle the flights in the air first, unless the card steps take it or the copy was made after the submission before this one was prepared (no flight in the air can name it). Test: 4 to 19 KB a frame on the card, 0 on the CPU, 0 settles.

   **Step 2c (`VICTORY_PC_MEMORY_BAR_COPIED`, on with 2b; `0`: 2b's marks again).** With the hazard handled, buffers the title's own copies fill (uploads, about 2.3 GB of the CPU-only data) go to one-sided BAR copies too. Step 2's budget default rises from 1024 to 2048 MB, still within a fifth of the card's budget left free. The cost to watch: a title copy into such a copy is a declared GPU write, and its landing reads the copy's bytes back over the bus (the step 2b line's "on the card at their place").

4. **Descriptor heap mirroring.** The game writes descriptor records into its heaps in its own memory, and a heap round mirrors the changed ones into host heaps before each submission.
   - **What exists, not to be redone:**
     - write-watch dirty tracking of heap pages;
     - comparing each record with the one last seen, in place (`VICTORY_SYNC_IN_PLACE`);
     - skipping a slot already made from the same record;
     - rounds on six threads in small jobs (`VICTORY_SYNC_FINE`);
     - the round on a thread of its own beside the preparing (`VICTORY_HEAP_SYNC_ASIDE`), with early rounds every 4 ms (`VICTORY_HEAP_SYNC_EARLY`);
     - views made in a per-thread staging slot and copied (`VICTORY_VIEW_COPY`).
   - **Measured (open world, 2026-11-29).** The round's thread works 17.6 to 19.6 ms a frame and the submission-preparing thread waits 5.5 to 6.3 ms a frame for it (12 to 14 ms in the worst frames: 1% lows). A round looks at about 540,000 slots to find about 16,000 changed records: 4.3 ms asking the write watch, 2.7 ms reading and comparing, 9.2 ms making (wall time over six threads, about 3 µs of CPU a record). Most records made are null views: buffer views left for the draw that reads them, written null meanwhile so a slot never shows a stale descriptor.
   - **Done: null views copied (`VICTORY_NULL_COPY`, on).** Each kind of null descriptor (2D, raw buffer, textures by dimension, constant buffer, unordered views by dimension) is made once in a heap the card doesn't see. Every later null is a `CopyDescriptorsSimple` into the same staging slot, instead of a `Create*View` the driver encodes anew. Same bytes, same path afterwards.
   - **Done: timing split (`VICTORY_DESC_SPLIT=1`).** Making is split into stale-view notes, views and twins, nulls, putting, and keeping and retiring, summed over threads.
   - **Measured with the split (2026-11-29).** Summed over threads per frame: noting stale views 35–73 ms, making views and twins 8.6–24 ms, keeping and retiring 2.7–8.6 ms, putting 1.1–2.2 ms, nulls 0.6–1.2 ms (copied). The null copies changed the wait little (5.7 ms against 5.5); noting dominates. For every record, noting took two per-heap locks, the texture queue's and the placed-texture spans', though for most records (buffer views, tables' slots) there was nothing in either to take out.
   - **Done: fewer locks (`VICTORY_NOTE_SKIP`, on).** Each of the two structures keeps a lock-free bitset of the slots it may hold. It's set under its lock before a slot goes in (both ways into the queue, the one way into the spans) and cleared when the slot is taken out. A write with nothing to take out finds the bit clear and skips the lock. The result is one a lock could also have given: a removal ordered before a concurrent insertion.
   - **Then.** A cache of made views by record (view index and generation), copied like the nulls. It needs invalidation whenever a view's host backing changes (texture copies remade, buffer copies let go); a stale cached descriptor would name freed memory. It's worth building if the split shows views and twins dominate.
5. **Narrower write-watch asks.** The submissions' ask spans about 1 GB in 16–19 asks a frame (3.3–4.6 ms, constant whether moving or not). It can be narrowed to what the census shows is CPU-written. `VICTORY_ASK_GAP_KB` (8192 by default) can be tuned today.
6. **Adaptive residency.** Cold copies move to system memory under VRAM pressure, and hot ones come back.

Each step keeps the existing path as its fallback and is measured on its own before the next.
