import lake from '../../../gallery/assets/lake.svg?url';
import { defineGallery } from '../../gallery';
import { Grid } from '../../layout/Grid';
import { Badge } from '../Badge/Badge';
import { StatusLabel } from '../StatusLabel/StatusLabel';
import { Symbol } from '../Symbol/Symbol';
import { MediaCard } from './MediaCard';

export default [
  defineGallery({
    name: 'MediaCard',
    options: MediaCard.options,
    render: ({ stacked }) => (
      <Grid min="sm">
        <MediaCard
          href="#lake"
          title="Lake at dawn, from the north shore"
          subtitle="Photo"
          meta="12 Mar · 2.4 MB"
          image={{ src: lake, alt: 'A mountain lake under an early sky' }}
          stacked={stacked === 'stacked'}
          status={<Badge label="photos">4</Badge>}
        />
        <MediaCard
          href="#manual"
          title="Bike repair manual"
          subtitle="PDF"
          meta="3 Feb · 860 KB"
          symbol={<Symbol icon="file-text" hue="orange" size="xl" />}
          status={<StatusLabel label="Reading" tone="info" />}
        />
        <MediaCard
          href="#ideas"
          title="Ideas for the garden, spring and summer, before the rains come back"
          subtitle="Note"
          meta="Yesterday"
          excerpt={'Raised beds by the fence.\nTomatoes, basil and beans.\nAsk about the water barrel at the market on Saturday morning, and look for a second one for the shed.'}
        />
      </Grid>
    ),
    extras: [
      {
        label: 'Without a top',
        render: () => (
          <Grid min="sm">
            <MediaCard href="#empty" title="Untitled" meta="Just now" />
          </Grid>
        ),
      },
    ],
  }),
];
