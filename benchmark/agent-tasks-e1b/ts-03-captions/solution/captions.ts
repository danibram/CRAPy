// Purpose: Export a plain text transcript.
// Invariants: Include only nonblank cues from published scenes in playback order.
// Verify: node --test captions.test.ts

export type Cue = { text: string; speaker?: string };
export type Scene = { published: boolean; cues: Cue[] };

function cueLine(cue: Cue): string {
  const text = cue.text.trim();
  const speaker = cue.speaker?.trim();
  return speaker && text ? speaker + ": " + text : text;
}

export function transcript(scenes: Scene[]): string {
  const lines: string[] = [];
  for (const scene of scenes) {
    if (!scene.published) continue;
    for (const cue of scene.cues) {
      const line = cueLine(cue);
      if (line) lines.push(line);
    }
  }
  return lines.join("\n");
}
