import { defineGallery } from '../../gallery';
import { Card } from '../Card/Card';
import { Map, type MapMarker, type MapPoint } from './Map';

/** A fictional drive along the public lakeside road at Hatirjheel, Dhaka, oldest first. */
export const sampleTrail: MapPoint[] = [
  { lat: 23.7556, lng: 90.3985 },
  { lat: 23.7571, lng: 90.4012 },
  { lat: 23.7583, lng: 90.4041 },
  { lat: 23.7596, lng: 90.4068 },
  { lat: 23.7614, lng: 90.4089 },
  { lat: 23.7633, lng: 90.4102 },
  { lat: 23.7652, lng: 90.4111 },
];

export const sampleMoving: MapMarker = {
  id: 'hatchback',
  lat: 23.7652,
  lng: 90.4111,
  tone: 'success',
  heading: 20,
  label: 'Blue hatchback',
  detail: 'Moving, 32 km/h',
  pulse: true,
};

/** Parked beside the public Ramna Park. */
export const sampleParked: MapMarker = {
  id: 'van',
  lat: 23.7381,
  lng: 90.3985,
  tone: 'neutral',
  label: 'White van',
  detail: 'Parked for 2 hours',
};

export default [
  defineGallery({
    name: 'Map',
    options: Map.options,
    render: ({ size }) => (
      <Card>
        {/* Each region on a page needs its own name */}
        <Map label={size === 'tall' ? 'Car positions, tall' : 'Car positions'} markers={[sampleMoving, sampleParked]} trail={sampleTrail} size={size} />
      </Card>
    ),
    extras: [
      {
        label: 'One parked car',
        render: () => (
          <Card>
            <Map label="White van position" markers={[sampleParked]} />
          </Card>
        ),
      },
      {
        label: 'No positions yet',
        render: () => (
          <Card>
            <Map label="Car positions, none yet" markers={[]} emptyMessage="No positions yet." />
          </Card>
        ),
      },
    ],
  }),
];
