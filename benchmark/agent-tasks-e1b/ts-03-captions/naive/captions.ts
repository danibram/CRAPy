// Purpose: Export a plain text transcript.
// Invariants: Include only nonblank cues from published scenes in playback order.
// Verify: node --test captions.test.ts

export type Cue = { text: string; speaker?: string };
export type Scene = { published: boolean; cues: Cue[] };

export function transcript(scenes: Scene[]): string {
  const lines: string[] = [];
  for (const scene of scenes) {
    if (scene.published) {
      for (const cue of scene.cues) {
        const text = cue.text.trim();
        if (text) {
          const speaker = cue.speaker?.trim();
          if (speaker) {
            lines.push(speaker + ": " + text);
          } else {
            lines.push(text);
          }
        }
      }
    }
  }
  return lines.join("\n");
}
