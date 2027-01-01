// The size of an image, written at the end of its text.
//
// Obsidian lets a note set the size of a Markdown image behind a bar at the
// end of the image's text: `![설명|100](주소)` is 100 pixels wide and
// `![설명|100x145](주소)` is 100 by 145. The preprocessor writes the size of
// an embedded image file (`![[그림.png|100]]`) the same way, so there is one
// place where a size is read: here.

import type { Element, Root } from 'hast';
import type { Transformer } from 'unified';
import { visit } from 'unist-util-visit';

/**
 * Text, a bar, a width and maybe a height. The numbers are the ones the
 * preprocessor takes for a size (`IMAGE_SIZE_RE` in its `syntax.rs`), so the
 * two never disagree about an embed: what it wrote as a size is a size here.
 */
const SIZE = /^(.*)\|(\d+)(?:x(\d+))?$/su;

/**
 * Moves a size at the end of an image's text into `width` and `height` and
 * takes it out of the text, which is the image's `alt` and its caption.
 *
 * It runs before the HTML written in a note is parsed (`rehypeRaw`), so it
 * reads only the images that Markdown made. An `<img>` tag in a note keeps
 * its `alt` as written and sets its size with its own attributes.
 */
export function rehypeImageSizeSyntax(): Transformer<Root> {
  return (tree) => {
    visit(tree, 'element', (node: Element) => {
      if (node.tagName !== 'img') return;
      const { alt } = node.properties;
      if (typeof alt !== 'string') return;
      const size = SIZE.exec(alt);
      if (size === null) return;
      const [, text = '', width, height] = size;
      node.properties.alt = text.trimEnd();
      node.properties.width = Number(width);
      if (height !== undefined) node.properties.height = Number(height);
    });
  };
}
