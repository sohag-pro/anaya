import { defineGallery } from '../../gallery';
import { Card } from '../Card/Card';
import { Prose } from './Prose';

const note = `Garden plan

Raised beds along the fence, two of them, each about a metre wide. Tomatoes and basil in the first, beans in the second.

Shopping: compost, twine, a water barrel.
Ask at the market on Saturday.

Seed catalogue: https://seeds.example.org/catalogue/spring/vegetables/heirloom-tomatoes-and-climbing-beans`;

const log = `$ backup run --target nas
12:04:01 starting snapshot 2026-12-25
12:04:09 copied 1,204 files (3.1 GB)
12:04:10 done in 9.2 s`;

export default [
  defineGallery({
    name: 'Prose',
    options: Prose.options,
    render: ({ mono }) => (
      <Card>
        {mono === 'mono' ? <Prose mono>{log}</Prose> : <Prose>{note}</Prose>}
      </Card>
    ),
  }),
];
