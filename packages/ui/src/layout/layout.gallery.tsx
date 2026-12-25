import { defineGallery } from '../gallery';
import { Columns } from './Columns';
import { Grid } from './Grid';
import { Page } from './Page';
import { Row } from './Row';
import { Stack } from './Stack';

export default [
  defineGallery({
    name: 'Page',
    options: Page.options,
    render: ({ width }) => (
      <Page width={width}>
        <Stack>
          <span>One</span>
          <span>Two</span>
          <span>Three</span>
        </Stack>
      </Page>
    ),
  }),
  defineGallery({
    name: 'Stack',
    options: Stack.options,
    render: ({ gap }) => (
      <Stack gap={gap}>
        <span>One</span>
        <span>Two</span>
        <span>Three</span>
      </Stack>
    ),
  }),
  defineGallery({
    name: 'Row',
    options: Row.options,
    render: ({ gap }) => (
      <Row gap={gap} wrap>
        <span>One</span>
        <span>Two</span>
        <span>Three</span>
      </Row>
    ),
  }),
  defineGallery({
    name: 'Grid',
    options: Grid.options,
    render: ({ min }) => (
      <Grid min={min}>
        <span>One</span>
        <span>Two</span>
        <span>Three</span>
        <span>Four</span>
      </Grid>
    ),
  }),
  defineGallery({
    name: 'Columns',
    options: Columns.options,
    render: ({ ratio }) => (
      <Columns ratio={ratio}>
        <span>One</span>
        <span>Two</span>
        <span>Three</span>
      </Columns>
    ),
  }),
];
