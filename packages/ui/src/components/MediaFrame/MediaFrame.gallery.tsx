import desk from '../../../gallery/assets/desk.svg?url';
import { defineGallery } from '../../gallery';
import { Card } from '../Card/Card';
import { MediaFrame } from './MediaFrame';

// No video or PDF ships with the gallery, so those two kinds show their empty player and frame.
export default [
  defineGallery({
    name: 'MediaFrame',
    options: MediaFrame.options,
    render: ({ kind }) => (
      <Card>
        {kind === 'image' ? (
          <MediaFrame kind="image" src={desk} alt="A desk with a monitor, a plant and a sheet of paper" />
        ) : (
          <MediaFrame kind={kind} src="about:blank" title={kind === 'video' ? 'Garden walk video' : 'Bike repair manual'} />
        )}
      </Card>
    ),
  }),
];
